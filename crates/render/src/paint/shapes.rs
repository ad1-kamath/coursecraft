//! Shape, path, outline, gradient, and picture fills, plus mesh and pattern caches.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use coursecraft_course::{DashStyle, LineJoin, ShapeKind};
use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Stroke, pos2, vec2};

use crate::compose::{ResolvedFill, ResolvedOutline, ResolvedPath};
use crate::media::{MediaCache, MediaSource, MediaView};
use crate::path_geometry::{PathMeshSpec, path_mesh};
use crate::shape_fill::{StrokeJoin, fill_contours, fill_contours_uv, stroke_contours_with_join};
pub use crate::shape_geometry::ellipse_segment_count;
use crate::shape_geometry::shape_contours_with_detail;

use super::{FULL_UV, apply_dim};

/// Default maximum number of cached shape/gradient/outline meshes per [`egui::Context`].
pub const DEFAULT_SHAPE_MESH_CACHE_MAX: usize = 256;

const SHAPE_MESH_CACHE_ID: &str = "coursecraft-shape-mesh-cache";

/// Whether `rect` can hold a shape of `kind`: positive for every shape,
/// except a line shape, which may have one zero side (its band reaches
/// past that edge). Finite coordinates are checked by the callers.
fn shape_rect_usable(rect: Rect, kind: ShapeKind) -> bool {
    rect.is_positive()
        || (crate::shape_geometry::is_line_shape(kind)
            && rect.width() >= 0.0
            && rect.height() >= 0.0
            && (rect.width() > 0.0 || rect.height() > 0.0))
}

fn f32_bits(v: f32) -> u32 {
    if v.is_nan() {
        f32::NAN.to_bits()
    } else if v == 0.0 {
        0.0_f32.to_bits()
    } else {
        v.to_bits()
    }
}

fn dash_tag(dash: DashStyle) -> u8 {
    match dash {
        DashStyle::Solid => 0,
        DashStyle::Dash => 1,
        DashStyle::Dot => 2,
        DashStyle::DashDot => 3,
        DashStyle::Custom => 4,
    }
}

fn join_tag(join: LineJoin) -> u8 {
    match join {
        LineJoin::Miter => 0,
        LineJoin::Round => 1,
        LineJoin::Bevel => 2,
    }
}

fn cap_tag(cap: coursecraft_course::LineCap) -> u8 {
    match cap {
        coursecraft_course::LineCap::Flat => 0,
        coursecraft_course::LineCap::Round => 1,
        coursecraft_course::LineCap::Square => 2,
    }
}

struct MeshHash {
    h1: u64,
    h2: u64,
}

impl MeshHash {
    fn new() -> Self {
        Self {
            h1: 0xcbf2_9ce4_8422_2325,
            h2: 0x8422_2325_cbf2_9ce4,
        }
    }

    fn write_bytes(&mut self, bytes: &[u8]) {
        const P1: u64 = 0x0000_0100_0000_01b3;
        const P2: u64 = 0x9e37_79b9_7f4a_7c15;
        for &b in bytes {
            self.h1 ^= u64::from(b);
            self.h1 = self.h1.wrapping_mul(P1);
            self.h2 = self.h2.wrapping_mul(P2) ^ u64::from(b).wrapping_add(0x51);
        }
    }

    fn write_u8(&mut self, v: u8) {
        self.write_bytes(&[v]);
    }

    fn write_u32(&mut self, v: u32) {
        self.write_bytes(&v.to_le_bytes());
    }

    fn write_u64(&mut self, v: u64) {
        self.write_bytes(&v.to_le_bytes());
    }

    fn write_str(&mut self, s: &str) {
        self.write_u64(s.len() as u64);
        self.write_bytes(s.as_bytes());
    }

    fn finish(self) -> (u64, u64) {
        (self.h1, self.h2)
    }
}

#[derive(Clone, PartialEq, Eq)]
enum ShapeMeshStyleKey {
    Solid([u8; 4]),
    Linear {
        angle_bits: u32,
        stops: Vec<([u8; 4], u32)>,
        dimmed: bool,
        opacity_bits: u32,
    },
    Radial {
        center_bits: [u32; 2],
        stops: Vec<([u8; 4], u32)>,
        dimmed: bool,
        opacity_bits: u32,
    },
    Pattern {
        preset: String,
        fg: [u8; 4],
        bg: [u8; 4],
    },
    Outline {
        color: [u8; 4],
        width_bits: u32,
        dash: u8,
        dash_pattern: Option<Vec<u32>>,
        join: u8,
        cap: u8,
        miter_limit_bits: Option<u32>,
    },
    InnerShadow {
        color: [u8; 4],
        reach: [u32; 4],
    },
}

enum BorrowedMeshStyle<'a> {
    Solid([u8; 4]),
    Linear {
        angle_bits: u32,
        stops: &'a [crate::compose::ResolvedGradientStop],
        dimmed: bool,
        opacity_bits: u32,
    },
    Radial {
        center_bits: [u32; 2],
        stops: &'a [crate::compose::ResolvedGradientStop],
        dimmed: bool,
        opacity_bits: u32,
    },
    Pattern {
        preset: &'a str,
        fg: [u8; 4],
        bg: [u8; 4],
    },
    Outline {
        color: [u8; 4],
        width_bits: u32,
        dash: u8,
        dash_pattern: Option<&'a [f32]>,
        join: u8,
        cap: u8,
        miter_limit_bits: Option<u32>,
    },
    InnerShadow {
        color: [u8; 4],
        /// Offset, blur and soft edge in screen points.
        reach: [u32; 4],
    },
}

impl BorrowedMeshStyle<'_> {
    fn to_owned(&self) -> ShapeMeshStyleKey {
        match self {
            Self::Solid(color) => ShapeMeshStyleKey::Solid(*color),
            Self::Linear {
                angle_bits,
                stops,
                dimmed,
                opacity_bits,
            } => ShapeMeshStyleKey::Linear {
                angle_bits: *angle_bits,
                stops: stops
                    .iter()
                    .map(|s| (s.color.to_array(), f32_bits(s.position)))
                    .collect(),
                dimmed: *dimmed,
                opacity_bits: *opacity_bits,
            },
            Self::Radial {
                center_bits,
                stops,
                dimmed,
                opacity_bits,
            } => ShapeMeshStyleKey::Radial {
                center_bits: *center_bits,
                stops: stops
                    .iter()
                    .map(|s| (s.color.to_array(), f32_bits(s.position)))
                    .collect(),
                dimmed: *dimmed,
                opacity_bits: *opacity_bits,
            },
            Self::Pattern { preset, fg, bg } => ShapeMeshStyleKey::Pattern {
                preset: (*preset).to_owned(),
                fg: *fg,
                bg: *bg,
            },
            Self::Outline {
                color,
                width_bits,
                dash,
                dash_pattern,
                join,
                cap,
                miter_limit_bits,
            } => ShapeMeshStyleKey::Outline {
                color: *color,
                width_bits: *width_bits,
                dash: *dash,
                dash_pattern: dash_pattern.map(|p| p.iter().copied().map(f32_bits).collect()),
                join: *join,
                cap: *cap,
                miter_limit_bits: *miter_limit_bits,
            },
            Self::InnerShadow { color, reach } => ShapeMeshStyleKey::InnerShadow {
                color: *color,
                reach: *reach,
            },
        }
    }

    fn matches(&self, owned: &ShapeMeshStyleKey) -> bool {
        match (self, owned) {
            (Self::Solid(a), ShapeMeshStyleKey::Solid(b)) => a == b,
            (
                Self::Linear {
                    angle_bits: a_ang,
                    stops: a_stops,
                    dimmed: a_dim,
                    opacity_bits: a_op,
                },
                ShapeMeshStyleKey::Linear {
                    angle_bits: b_ang,
                    stops: b_stops,
                    dimmed: b_dim,
                    opacity_bits: b_op,
                },
            ) => {
                a_ang == b_ang
                    && a_dim == b_dim
                    && a_op == b_op
                    && a_stops.len() == b_stops.len()
                    && a_stops
                        .iter()
                        .zip(b_stops.iter())
                        .all(|(s, (c, p))| s.color.to_array() == *c && f32_bits(s.position) == *p)
            }
            (
                Self::Radial {
                    center_bits: a_c,
                    stops: a_stops,
                    dimmed: a_dim,
                    opacity_bits: a_op,
                },
                ShapeMeshStyleKey::Radial {
                    center_bits: b_c,
                    stops: b_stops,
                    dimmed: b_dim,
                    opacity_bits: b_op,
                },
            ) => {
                a_c == b_c
                    && a_dim == b_dim
                    && a_op == b_op
                    && a_stops.len() == b_stops.len()
                    && a_stops
                        .iter()
                        .zip(b_stops.iter())
                        .all(|(s, (c, p))| s.color.to_array() == *c && f32_bits(s.position) == *p)
            }
            (
                Self::Pattern {
                    preset: a_p,
                    fg: a_fg,
                    bg: a_bg,
                },
                ShapeMeshStyleKey::Pattern {
                    preset: b_p,
                    fg: b_fg,
                    bg: b_bg,
                },
            ) => a_fg == b_fg && a_bg == b_bg && *a_p == b_p.as_str(),
            (
                Self::Outline {
                    color: a_col,
                    width_bits: a_w,
                    dash: a_dash,
                    dash_pattern: a_pat,
                    join: a_join,
                    cap: a_cap,
                    miter_limit_bits: a_miter,
                },
                ShapeMeshStyleKey::Outline {
                    color: b_col,
                    width_bits: b_w,
                    dash: b_dash,
                    dash_pattern: b_pat,
                    join: b_join,
                    cap: b_cap,
                    miter_limit_bits: b_miter,
                },
            ) => {
                a_col == b_col
                    && a_w == b_w
                    && a_dash == b_dash
                    && a_join == b_join
                    && a_cap == b_cap
                    && a_miter == b_miter
                    && match (a_pat, b_pat) {
                        (None, None) => true,
                        (Some(ap), Some(bp)) => {
                            ap.len() == bp.len()
                                && ap.iter().zip(bp.iter()).all(|(&a, &b)| f32_bits(a) == b)
                        }
                        _ => false,
                    }
            }
            (
                Self::InnerShadow {
                    color: a_col,
                    reach: a_reach,
                },
                ShapeMeshStyleKey::InnerShadow {
                    color: b_col,
                    reach: b_reach,
                },
            ) => a_col == b_col && a_reach == b_reach,
            _ => false,
        }
    }

    fn write_hash(&self, h: &mut MeshHash) {
        match self {
            Self::Solid(color) => {
                h.write_u8(1);
                h.write_bytes(color);
            }
            Self::Linear {
                angle_bits,
                stops,
                dimmed,
                opacity_bits,
            } => {
                h.write_u8(2);
                h.write_u32(*angle_bits);
                h.write_u8(u8::from(*dimmed));
                h.write_u32(*opacity_bits);
                h.write_u64(stops.len() as u64);
                for s in *stops {
                    h.write_bytes(&s.color.to_array());
                    h.write_u32(f32_bits(s.position));
                }
            }
            Self::Radial {
                center_bits,
                stops,
                dimmed,
                opacity_bits,
            } => {
                h.write_u8(3);
                h.write_u32(center_bits[0]);
                h.write_u32(center_bits[1]);
                h.write_u8(u8::from(*dimmed));
                h.write_u32(*opacity_bits);
                h.write_u64(stops.len() as u64);
                for s in *stops {
                    h.write_bytes(&s.color.to_array());
                    h.write_u32(f32_bits(s.position));
                }
            }
            Self::Pattern { preset, fg, bg } => {
                h.write_u8(4);
                h.write_str(preset);
                h.write_bytes(fg);
                h.write_bytes(bg);
            }
            Self::Outline {
                color,
                width_bits,
                dash,
                dash_pattern,
                join,
                cap,
                miter_limit_bits,
            } => {
                h.write_u8(5);
                h.write_bytes(color);
                h.write_u32(*width_bits);
                h.write_u8(*dash);
                h.write_u8(*join);
                h.write_u8(*cap);
                if let Some(m) = miter_limit_bits {
                    h.write_u8(1);
                    h.write_u32(*m);
                } else {
                    h.write_u8(0);
                }
                if let Some(pat) = dash_pattern {
                    h.write_u8(1);
                    h.write_u64(pat.len() as u64);
                    for &v in *pat {
                        h.write_u32(f32_bits(v));
                    }
                } else {
                    h.write_u8(0);
                }
            }
            Self::InnerShadow { color, reach } => {
                h.write_u8(6);
                h.write_bytes(color);
                for bits in reach {
                    h.write_u32(*bits);
                }
            }
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
struct ShapeMeshKey {
    kind: ShapeKind,
    width_bits: u32,
    height_bits: u32,
    ppp_bits: u32,
    curve_detail: usize,
    adjust_bits: Vec<u32>,
    style: ShapeMeshStyleKey,
}

struct BorrowedShapeMeshKey<'a> {
    kind: ShapeKind,
    width_bits: u32,
    height_bits: u32,
    ppp_bits: u32,
    curve_detail: usize,
    adjust: &'a [f32],
    style: BorrowedMeshStyle<'a>,
}

impl BorrowedShapeMeshKey<'_> {
    fn hash128(&self) -> (u64, u64) {
        let mut h = MeshHash::new();
        // ShapeKind derives Hash; hash its discriminant stably via Debug or std::hash.
        let mut kind_hasher = std::collections::hash_map::DefaultHasher::new();
        std::hash::Hash::hash(&self.kind, &mut kind_hasher);
        h.write_u64(std::hash::Hasher::finish(&kind_hasher));
        h.write_u32(self.width_bits);
        h.write_u32(self.height_bits);
        h.write_u32(self.ppp_bits);
        h.write_u64(self.curve_detail as u64);
        h.write_u64(self.adjust.len() as u64);
        for &v in self.adjust {
            h.write_u32(f32_bits(v));
        }
        self.style.write_hash(&mut h);
        h.finish()
    }

    fn to_owned(&self) -> ShapeMeshKey {
        ShapeMeshKey {
            kind: self.kind,
            width_bits: self.width_bits,
            height_bits: self.height_bits,
            ppp_bits: self.ppp_bits,
            curve_detail: self.curve_detail,
            adjust_bits: self.adjust.iter().copied().map(f32_bits).collect(),
            style: self.style.to_owned(),
        }
    }

    fn matches(&self, owned: &ShapeMeshKey) -> bool {
        self.kind == owned.kind
            && self.width_bits == owned.width_bits
            && self.height_bits == owned.height_bits
            && self.ppp_bits == owned.ppp_bits
            && self.curve_detail == owned.curve_detail
            && self.adjust.len() == owned.adjust_bits.len()
            && self
                .adjust
                .iter()
                .zip(owned.adjust_bits.iter())
                .all(|(&a, &b)| f32_bits(a) == b)
            && self.style.matches(&owned.style)
    }
}

struct ShapeMeshEntry {
    key: ShapeMeshKey,
    mesh: Arc<egui::Mesh>,
    last_used: u64,
}

struct ShapeMeshCache {
    buckets: HashMap<(u64, u64), Vec<ShapeMeshEntry>>,
    total_entries: usize,
    max_entries: usize,
    tick: u64,
}

#[cfg(test)]
#[test]
fn m100_s12_mesh_cache_hits_when_unchanged_and_keys_on_detail() {
    let ctx = egui::Context::default();
    let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(843.0, 720.0));
    let paint_at = |ppp| {
        ctx.set_pixels_per_point(ppp);
        let output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(rect),
                ..Default::default()
            },
            |ui| {
                paint_shape(ui.painter(), rect, ShapeKind::Ellipse, &[], Color32::WHITE);
            },
        );
        output.drop_without_applying_deltas();
        let cache = shape_mesh_cache(&ctx);
        let guard = cache.lock().expect("shape cache");
        let detail = ellipse_segment_count(rect.width() * 0.5 * ppp);
        let entry = guard
            .buckets
            .values()
            .flatten()
            .find(|entry| entry.key.curve_detail == detail)
            .expect("cached detail bucket");
        (guard.total_entries, Arc::clone(&entry.mesh))
    };
    let (entries, first) = paint_at(1.0);
    assert_eq!(entries, 1);
    let (entries, second) = paint_at(1.0);
    assert_eq!(entries, 1);
    assert!(Arc::ptr_eq(&first, &second));
    let (entries, finer) = paint_at(2.0);
    assert_eq!(entries, 2);
    assert!(finer.vertices.len() > first.vertices.len());

    let mut key = BorrowedShapeMeshKey {
        kind: ShapeKind::Ellipse,
        width_bits: f32_bits(rect.width()),
        height_bits: f32_bits(rect.height()),
        ppp_bits: f32_bits(1.0),
        curve_detail: 96,
        adjust: &[],
        style: BorrowedMeshStyle::Solid(Color32::WHITE.to_array()),
    };
    let (hash, owned) = (key.hash128(), key.to_owned());
    key.curve_detail = 128;
    assert_ne!(key.hash128(), hash);
    assert!(!key.matches(&owned));
    assert!(key.to_owned() != owned);
}

impl ShapeMeshCache {
    fn new(max_entries: usize) -> Self {
        Self {
            buckets: HashMap::new(),
            total_entries: 0,
            max_entries,
            tick: 0,
        }
    }

    fn get(&mut self, hash: (u64, u64), key: &BorrowedShapeMeshKey<'_>) -> Option<Arc<egui::Mesh>> {
        if self.max_entries == 0 {
            return None;
        }
        let bucket = self.buckets.get_mut(&hash)?;
        for entry in bucket.iter_mut() {
            if key.matches(&entry.key) {
                self.tick = self.tick.saturating_add(1);
                entry.last_used = self.tick;
                return Some(Arc::clone(&entry.mesh));
            }
        }
        None
    }

    fn insert(&mut self, hash: (u64, u64), key: ShapeMeshKey, mesh: Arc<egui::Mesh>) {
        if self.max_entries == 0 {
            return;
        }
        self.tick = self.tick.saturating_add(1);
        let tick = self.tick;
        let bucket = self.buckets.entry(hash).or_default();
        if let Some(existing) = bucket.iter_mut().find(|e| e.key == key) {
            existing.mesh = mesh;
            existing.last_used = tick;
            return;
        }
        bucket.push(ShapeMeshEntry {
            key,
            mesh,
            last_used: tick,
        });
        self.total_entries = self.total_entries.saturating_add(1);
        self.evict_excess();
    }

    fn set_limit(&mut self, max_entries: usize) {
        self.max_entries = max_entries;
        if max_entries == 0 {
            self.clear();
        } else {
            self.evict_excess();
        }
    }

    fn clear(&mut self) {
        self.buckets.clear();
        self.total_entries = 0;
    }

    fn evict_excess(&mut self) {
        while self.total_entries > self.max_entries {
            let mut oldest: Option<(u64, (u64, u64), usize)> = None;
            for (&hash, bucket) in &self.buckets {
                for (idx, entry) in bucket.iter().enumerate() {
                    if oldest.is_none_or(|(best_tick, _, _)| entry.last_used < best_tick) {
                        oldest = Some((entry.last_used, hash, idx));
                    }
                }
            }
            let Some((_, hash, idx)) = oldest else {
                break;
            };
            let mut remove_bucket = false;
            if let Some(bucket) = self.buckets.get_mut(&hash) {
                if idx < bucket.len() {
                    bucket.swap_remove(idx);
                    self.total_entries = self.total_entries.saturating_sub(1);
                }
                remove_bucket = bucket.is_empty();
            }
            if remove_bucket {
                self.buckets.remove(&hash);
            }
        }
    }
}

fn shape_mesh_cache(ctx: &egui::Context) -> Arc<Mutex<ShapeMeshCache>> {
    let id = egui::Id::unique(SHAPE_MESH_CACHE_ID);
    if let Some(existing) = ctx.data(|d| d.get_temp::<Arc<Mutex<ShapeMeshCache>>>(id)) {
        return existing;
    }
    let created = Arc::new(Mutex::new(ShapeMeshCache::new(
        DEFAULT_SHAPE_MESH_CACHE_MAX,
    )));
    ctx.data_mut(|d| {
        if let Some(existing) = d.get_temp::<Arc<Mutex<ShapeMeshCache>>>(id) {
            return existing;
        }
        d.insert_temp(id, Arc::clone(&created));
        created
    })
}

/// Set the maximum number of entries retained in the per-context shape mesh cache.
///
/// Passing `0` disables caching and clears existing entries.
pub fn set_shape_mesh_cache_limit(ctx: &egui::Context, max_entries: usize) {
    let cache = shape_mesh_cache(ctx);
    let mut guard = match cache.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    guard.set_limit(max_entries);
}

/// Clear all entries from the per-context shape mesh cache.
pub fn clear_shape_mesh_cache(ctx: &egui::Context) {
    let cache = shape_mesh_cache(ctx);
    let mut guard = match cache.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    guard.clear();
}

#[cfg(test)]
pub(crate) fn shape_mesh_cache_limit(ctx: &egui::Context) -> usize {
    let cache = shape_mesh_cache(ctx);
    let guard = match cache.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    guard.max_entries
}

fn cached_shape_mesh(
    ctx: &egui::Context,
    key: &BorrowedShapeMeshKey<'_>,
    build: impl FnOnce() -> egui::Mesh,
) -> Arc<egui::Mesh> {
    let hash = key.hash128();
    let cache = shape_mesh_cache(ctx);
    {
        let mut guard = match cache.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some(hit) = guard.get(hash, key) {
            return hit;
        }
    }

    #[cfg(debug_assertions)]
    crate::media::test_counts::note_shape_mesh_miss();

    let mesh = Arc::new(build());
    let owned_key = key.to_owned();
    {
        let mut guard = match cache.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.insert(hash, owned_key, Arc::clone(&mesh));
    }
    mesh
}

/// One inner shadow in screen points.
#[derive(Clone, Copy)]
pub(super) struct InnerShadowSpec {
    pub(super) color: Color32,
    pub(super) offset: egui::Vec2,
    pub(super) blur: f32,
    pub(super) soft_edge: f32,
}

impl InnerShadowSpec {
    fn style(&self) -> BorrowedMeshStyle<'static> {
        BorrowedMeshStyle::InnerShadow {
            color: self.color.to_array(),
            reach: [self.offset.x, self.offset.y, self.blur, self.soft_edge].map(f32_bits),
        }
    }
}

/// Side length above which a partially off-screen inner shadow is clipped to the
/// visible part of the painter before mesh subdivision.
const HUGE_INNER_SHADOW_SIDE: f32 = 2048.0;

fn visible_local_clip(painter: &Painter, rect: Rect) -> Option<Option<Rect>> {
    let clip = painter.clip_rect();
    if !super::rect_is_finite(clip) {
        return Some(None);
    }
    if !rect.intersects(clip) {
        return None;
    }
    if rect.width().max(rect.height()) <= HUGE_INNER_SHADOW_SIDE || clip.contains_rect(rect) {
        return Some(None);
    }
    let local = clip
        .translate(-rect.min.to_vec2())
        .expand(4.0)
        .intersect(Rect::from_min_size(Pos2::ZERO, rect.size()));
    local.is_positive().then_some(Some(local))
}

/// Paint one inner shadow of a shape. `build` makes its mesh from the shape's contours, which
/// start at the frame's corner; the mesh is kept while the shape and the shadow stay the same.
pub(super) fn paint_inner_shadow_of_shape(
    painter: &Painter,
    rect: Rect,
    kind: ShapeKind,
    adjust: &[f32],
    spec: &InnerShadowSpec,
    build: impl FnOnce(&[Vec<crate::shape_geometry::Pt>], Option<Rect>) -> egui::Mesh,
) {
    if !shape_rect_usable(rect, kind) || !super::rect_is_finite(rect) {
        return;
    }
    let Some(visible) = visible_local_clip(painter, rect) else {
        return;
    };
    let ppp = painter.pixels_per_point();
    if visible.is_some() {
        let contours = shape_contours_with_detail(kind, rect.width(), rect.height(), adjust, ppp);
        let mesh = build(&contours, visible);
        paint_translated_mesh(painter, &mesh, rect.min.to_vec2());
        return;
    }
    let key = BorrowedShapeMeshKey {
        kind,
        width_bits: f32_bits(rect.width()),
        height_bits: f32_bits(rect.height()),
        ppp_bits: f32_bits(ppp),
        curve_detail: ellipse_segment_count(rect.width().max(rect.height()) * 0.5 * ppp),
        adjust,
        style: spec.style(),
    };
    let mesh = cached_shape_mesh(painter.ctx(), &key, || {
        build(
            &shape_contours_with_detail(kind, rect.width(), rect.height(), adjust, ppp),
            None,
        )
    });
    paint_translated_mesh(painter, &mesh, rect.min.to_vec2());
}

/// [`paint_inner_shadow_of_shape`] for a drawn path.
pub(super) fn paint_inner_shadow_of_path(
    painter: &Painter,
    rect: Rect,
    path: &ResolvedPath,
    spec: &InnerShadowSpec,
    build: impl FnOnce(&[Vec<crate::shape_geometry::Pt>], Option<Rect>) -> egui::Mesh,
) {
    if !super::rect_is_finite(rect) {
        return;
    }
    let Some(visible) = visible_local_clip(painter, rect) else {
        return;
    };
    let ppp = painter.pixels_per_point();
    if visible.is_some() {
        let mesh = build(&path_fill_contours(path, rect.size(), ppp), visible);
        paint_translated_mesh(painter, &mesh, rect.min.to_vec2());
        return;
    }
    let (a, b) = path_fill_key(path, rect.size(), spec.color, ppp);
    let mut key = MeshHash::new();
    key.write_u64(a);
    key.write_u64(b);
    spec.style().write_hash(&mut key);
    let mesh = cached_path_mesh(painter.ctx(), key.finish(), || {
        build(&path_fill_contours(path, rect.size(), ppp), None)
    });
    paint_translated_mesh(painter, &mesh, rect.min.to_vec2());
}

/// The closed contours of a path, from its frame's corner.
fn path_fill_contours(
    path: &ResolvedPath,
    size: egui::Vec2,
    ppp: f32,
) -> Vec<Vec<crate::shape_geometry::Pt>> {
    let own = path.closed.then_some(&path.points);
    let subs = path.subpaths.iter().filter(|sub| sub.closed);
    own.into_iter()
        .chain(subs.map(|sub| &sub.points))
        .filter(|points| points.len() >= 3)
        .map(|points| {
            let points: Vec<crate::shape_geometry::Pt> = points
                .iter()
                .map(|p| (p.x * size.x, p.y * size.y))
                .collect();
            crate::path_geometry::flatten_with_detail(&points, path.style, None, true, ppp)
        })
        .collect()
}

/// A mesh kept beside the path fills under a hash of everything it depends on, from its
/// frame's corner.
fn cached_path_mesh(
    ctx: &egui::Context,
    key: (u64, u64),
    build: impl FnOnce() -> egui::Mesh,
) -> Arc<egui::Mesh> {
    let cache = path_fill_cache(ctx);
    let lock = || match cache.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if let Some(mesh) = lock().get(key) {
        return mesh;
    }
    #[cfg(debug_assertions)]
    crate::media::test_counts::note_shape_mesh_miss();
    let mesh = Arc::new(build());
    lock().insert(key, Arc::clone(&mesh));
    mesh
}

const PATH_FILL_CACHE_ID: &str = "coursecraft-path-fill-cache";
/// Path fill meshes kept per context.
const PATH_FILL_CACHE_MAX: usize = 512;

/// Solid path fills, triangulated once per path, size and colour, with the other meshes whose
/// key is a hash.
///
/// Meshes are stored relative to the path's frame corner, so a path that moves or
/// turns (the rotation is applied after painting) reuses its mesh. The key is a
/// 128-bit hash of everything the mesh depends on.
#[derive(Default)]
struct PathFillCache {
    entries: HashMap<(u64, u64), (Arc<egui::Mesh>, u64)>,
    tick: u64,
}

impl PathFillCache {
    fn get(&mut self, key: (u64, u64)) -> Option<Arc<egui::Mesh>> {
        self.tick = self.tick.saturating_add(1);
        let tick = self.tick;
        let entry = self.entries.get_mut(&key)?;
        entry.1 = tick;
        Some(Arc::clone(&entry.0))
    }

    fn insert(&mut self, key: (u64, u64), mesh: Arc<egui::Mesh>) {
        self.tick = self.tick.saturating_add(1);
        self.entries.insert(key, (mesh, self.tick));
        while self.entries.len() > PATH_FILL_CACHE_MAX {
            let Some(oldest) = self
                .entries
                .iter()
                .min_by_key(|(_, (_, used))| *used)
                .map(|(k, _)| *k)
            else {
                break;
            };
            self.entries.remove(&oldest);
        }
    }
}

fn path_fill_cache(ctx: &egui::Context) -> Arc<Mutex<PathFillCache>> {
    let id = egui::Id::unique(PATH_FILL_CACHE_ID);
    ctx.data_mut(|d| {
        d.get_temp_mut_or_insert_with(id, || Arc::new(Mutex::new(PathFillCache::default())))
            .clone()
    })
}

fn path_fill_key(path: &ResolvedPath, size: egui::Vec2, color: Color32, ppp: f32) -> (u64, u64) {
    let mut h = MeshHash::new();
    h.write_u32(f32_bits(size.x));
    h.write_u32(f32_bits(size.y));
    h.write_u32(f32_bits(ppp));
    h.write_bytes(&color.to_array());
    h.write_u8(path.style as u8);
    h.write_u8(u8::from(path.closed));
    let mut points = |pts: &[coursecraft_course::PathPoint], closed: bool| {
        h.write_u8(u8::from(closed));
        h.write_u64(pts.len() as u64);
        for p in pts {
            h.write_u32(f32_bits(p.x));
            h.write_u32(f32_bits(p.y));
        }
    };
    points(&path.points, path.closed);
    for sub in &path.subpaths {
        points(&sub.points, sub.closed);
    }
    h.finish()
}

fn paint_translated_mesh(painter: &Painter, base: &egui::Mesh, offset: egui::Vec2) {
    if base.is_empty() {
        return;
    }
    let mut mesh = base.clone();
    if offset != egui::Vec2::ZERO {
        for vertex in &mut mesh.vertices {
            vertex.pos += offset;
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// Default longest edge, in screen points, used when shading a gradient fill.
const GRADIENT_MAX_EDGE: f32 = 12.0;

fn active_gradient_max_edge(ctx: &egui::Context) -> f32 {
    let edge = crate::design::paint_quality(ctx).gradient_max_edge;
    if edge.is_finite() && edge > 0.0 {
        edge
    } else {
        GRADIENT_MAX_EDGE
    }
}

/// The rectangle an image's texture is drawn into inside its object frame.
///
/// With no crop the whole picture is aspect-fit and centred in `frame`, so a
/// frame whose proportions differ from the picture's is letterboxed, exactly as
/// before crops existed. With a crop the kept window fills `frame`.
///
/// Returns `None` when the frame, the texture size or the crop window cannot be
/// drawn safely (non-finite or empty).
#[must_use]
pub fn image_dest_rect(frame: Rect, tex_size: (f32, f32), crop: Option<Rect>) -> Option<Rect> {
    let frame_ok = [frame.min.x, frame.min.y, frame.max.x, frame.max.y]
        .iter()
        .all(|v| v.is_finite())
        && frame.width() > 0.0
        && frame.height() > 0.0;
    if !frame_ok {
        return None;
    }
    if let Some(crop) = crop {
        let crop_ok = [crop.min.x, crop.min.y, crop.max.x, crop.max.y]
            .iter()
            .all(|v| v.is_finite())
            && crop.width() > 0.0
            && crop.height() > 0.0;
        return crop_ok.then_some(frame);
    }
    let (tex_w, tex_h) = tex_size;
    if !(tex_w.is_finite() && tex_h.is_finite() && tex_w > 0.0 && tex_h > 0.0) {
        return None;
    }
    let aspect = tex_w / tex_h;
    let frame_aspect = frame.width() / frame.height();
    let (drawn_w, drawn_h) = if aspect > frame_aspect {
        (frame.width(), frame.width() / aspect)
    } else {
        (frame.height() * aspect, frame.height())
    };
    if !(drawn_w.is_finite() && drawn_h.is_finite() && drawn_w > 0.0 && drawn_h > 0.0) {
        return None;
    }
    Some(Rect::from_center_size(
        frame.center(),
        vec2(drawn_w, drawn_h),
    ))
}

/// Pixel size a picture occupies on screen, for vector rasterisation.
pub(crate) fn image_target_px(rect: Rect, pixels_per_point: f32) -> (u32, u32) {
    let ppp = if pixels_per_point.is_finite() && pixels_per_point > 0.0 {
        pixels_per_point
    } else {
        1.0
    };
    let convert = |value: f32| {
        if !value.is_finite() || value <= 0.0 {
            1
        } else {
            value.round().clamp(1.0, u32::MAX as f32) as u32
        }
    };
    (convert(rect.width() * ppp), convert(rect.height() * ppp))
}

/// Screen-space contours for a shape, or `None` when it cannot draw.
pub(super) fn screen_contours(
    rect: Rect,
    kind: ShapeKind,
    adjust: &[f32],
    ppp: f32,
) -> Option<Vec<Vec<crate::shape_fill::Pt>>> {
    if !shape_rect_usable(rect, kind)
        || ![rect.min.x, rect.min.y, rect.max.x, rect.max.y]
            .iter()
            .all(|value| value.is_finite())
    {
        return None;
    }
    let contours = shape_contours_with_detail(kind, rect.width(), rect.height(), adjust, ppp);
    if contours.is_empty() {
        return None;
    }
    Some(
        contours
            .into_iter()
            .map(|contour| {
                contour
                    .into_iter()
                    .map(|(x, y)| (rect.min.x + x, rect.min.y + y))
                    .collect()
            })
            .collect(),
    )
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color32::from_rgba_premultiplied(
        mix(a.r(), b.r()),
        mix(a.g(), b.g()),
        mix(a.b(), b.b()),
        mix(a.a(), b.a()),
    )
}

fn sample_gradient(stops: &[crate::compose::ResolvedGradientStop], t: f32) -> Color32 {
    sample_gradient_side(stops, t, t)
}

fn sample_gradient_side(
    stops: &[crate::compose::ResolvedGradientStop],
    t: f32,
    tri_mid_t: f32,
) -> Color32 {
    let Some(first) = stops.first() else {
        return Color32::TRANSPARENT;
    };
    let t = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        0.0
    };
    // Short-circuit to an end colour only when the sample (or its triangle)
    // is actually outside the stops. A hard step with duplicate stops at
    // 0.0 / 1.0 must not bleed the outer stop into interior edge triangles:
    // a vertex on the step whose triangle lies inside takes the interior
    // stop below instead (BH-A22).
    if t < first.position || (t <= first.position && tri_mid_t <= first.position) {
        return first.color;
    }
    if let Some(last) = stops.last()
        && (t > last.position || (t >= last.position && tri_mid_t >= last.position))
    {
        return last.color;
    }
    let prefer_right = tri_mid_t > t + 1e-6;
    for pair in stops.windows(2) {
        let (Some(a), Some(b)) = (pair.first(), pair.get(1)) else {
            continue;
        };
        let in_span = if prefer_right {
            t < b.position
        } else {
            t <= b.position
        };
        if in_span {
            let span = b.position - a.position;
            if span.abs() <= 1e-6 {
                return if prefer_right { b.color } else { a.color };
            }
            return lerp_color(a.color, b.color, (t - a.position) / span);
        }
    }
    stops.last().map_or(first.color, |stop| stop.color)
}

/// Paint a linear, radial, or pattern fill inside a shape's outline using [`ShapeMeshCache`].
#[allow(clippy::too_many_arguments)]
pub(super) fn paint_gradient_fill(
    painter: &Painter,
    rect: Rect,
    kind: ShapeKind,
    adjust: &[f32],
    style: &ResolvedFill,
    dimmed: bool,
    opacity: f32,
    fx: Option<&super::picture_fx::PictureFx>,
) {
    if !shape_rect_usable(rect, kind)
        || ![rect.min.x, rect.min.y, rect.max.x, rect.max.y]
            .iter()
            .all(|value| value.is_finite())
    {
        return;
    }
    let style_key = match style {
        ResolvedFill::Linear { angle, stops } => BorrowedMeshStyle::Linear {
            angle_bits: f32_bits(*angle),
            stops,
            dimmed,
            opacity_bits: f32_bits(opacity),
        },
        ResolvedFill::Radial { center, stops } => BorrowedMeshStyle::Radial {
            center_bits: [f32_bits(center[0]), f32_bits(center[1])],
            stops,
            dimmed,
            opacity_bits: f32_bits(opacity),
        },
        ResolvedFill::Pattern { preset, fg, bg } => BorrowedMeshStyle::Pattern {
            preset,
            fg: apply_dim(*fg, dimmed, opacity).to_array(),
            bg: apply_dim(*bg, dimmed, opacity).to_array(),
        },
        ResolvedFill::Picture { .. } => return,
    };
    let ppp = painter.pixels_per_point();
    let key = BorrowedShapeMeshKey {
        kind,
        width_bits: f32_bits(rect.width()),
        height_bits: f32_bits(rect.height()),
        ppp_bits: f32_bits(ppp),
        curve_detail: ellipse_segment_count(rect.width().max(rect.height()) * 0.5 * ppp),
        adjust,
        style: style_key,
    };
    let ctx = painter.ctx();
    let mesh = cached_shape_mesh(ctx, &key, || {
        let local_rect = Rect::from_min_size(pos2(0.0, 0.0), rect.size());
        let contours =
            shape_contours_with_detail(kind, local_rect.width(), local_rect.height(), adjust, ppp);
        if contours.is_empty() {
            return egui::Mesh::default();
        }
        build_gradient_mesh(ctx, ppp, local_rect, &contours, style, dimmed, opacity)
            .unwrap_or_default()
    });
    paint_mesh_with_fx(painter, &mesh, rect, kind, adjust, fx);
}

/// Paint a shape-local `base` mesh at `rect`, with a soft edge and reflection when `fx` asks.
fn paint_mesh_with_fx(
    painter: &Painter,
    base: &egui::Mesh,
    rect: Rect,
    kind: ShapeKind,
    adjust: &[f32],
    fx: Option<&super::picture_fx::PictureFx>,
) {
    match fx {
        Some(fx) if fx.is_active() => {
            let Some(contours) = screen_contours(rect, kind, adjust, painter.pixels_per_point())
            else {
                paint_translated_mesh(painter, base, rect.min.to_vec2());
                return;
            };
            let mut mesh = base.clone();
            for vertex in &mut mesh.vertices {
                vertex.pos += rect.min.to_vec2();
            }
            super::picture_fx::add_picture_mesh(painter, mesh, &contours, rect.max.y, fx);
        }
        _ => paint_translated_mesh(painter, base, rect.min.to_vec2()),
    }
}

fn pattern_pixel(preset: &str, x: usize, y: usize, n: usize) -> bool {
    match preset {
        "ltUpDiag" => (x + y).is_multiple_of(4),
        "wdUpDiag" => (x + y) % 8 < 3,
        "ltDnDiag" => (x + n - (y % n)).is_multiple_of(4),
        "wdDnDiag" => (x + n - (y % n)) % 8 < 3,
        "smCheck" => ((x / 4) + (y / 4)).is_multiple_of(2),
        "lgCheck" => ((x / 8) + (y / 8)).is_multiple_of(2),
        "dotGrid" => (x % 6) < 2 && (y % 6) < 2,
        "horz" | "ltHorz" => y.is_multiple_of(4),
        "wdHorz" => y % 8 < 3,
        "vert" | "ltVert" => x.is_multiple_of(4),
        "wdVert" => x % 8 < 3,
        "cross" => x.is_multiple_of(8) || y.is_multiple_of(8),
        "diagCross" => (x + y).is_multiple_of(8) || (x + n - (y % n)).is_multiple_of(8),
        "pct50" => (x + y).is_multiple_of(2),
        "pct10" => x.is_multiple_of(4) && y.is_multiple_of(4),
        "pct20" | "pct25" => x.is_multiple_of(2) && y.is_multiple_of(2),
        "pct75" | "pct80" => !(x.is_multiple_of(2) && y.is_multiple_of(2)),
        "pct90" => !(x.is_multiple_of(4) && y.is_multiple_of(4)),
        "dashVert" => x.is_multiple_of(4) && y % 8 < 4,
        "dashHorz" => y.is_multiple_of(4) && x % 8 < 4,
        "trellis" => (x + y) % 8 < 2 || (x + n - (y % n)) % 8 < 2,
        _ => (x + y).is_multiple_of(4),
    }
}

pub(super) const MAX_PATTERN_TILES: usize = 32;

#[derive(Clone)]
pub(super) struct PatternTileEntry {
    preset: String,
    fg: [u8; 4],
    bg: [u8; 4],
    handle: egui::TextureHandle,
}

#[derive(Clone, Default)]
pub(super) struct PatternTileCache {
    pub(super) entries: Vec<PatternTileEntry>,
}

pub(super) fn pattern_tile_cache_id() -> egui::Id {
    egui::Id::unique("cc_patt_tile_cache")
}

pub(super) fn pattern_tile_texture(
    ctx: &egui::Context,
    preset: &str,
    fg: Color32,
    bg: Color32,
) -> (egui::TextureHandle, f32) {
    let n = if preset == "dotGrid" {
        12usize
    } else {
        16usize
    };
    let fg_arr = fg.to_array();
    let bg_arr = bg.to_array();
    let cache_id = pattern_tile_cache_id();
    if let Some(handle) = ctx.data_mut(|d| {
        let cache = d.get_temp_mut_or_default::<PatternTileCache>(cache_id);
        let pos = cache
            .entries
            .iter()
            .position(|e| e.preset == preset && e.fg == fg_arr && e.bg == bg_arr)?;
        let entry = cache.entries.remove(pos);
        let handle = entry.handle.clone();
        cache.entries.push(entry);
        Some(handle)
    }) {
        return (handle, n as f32);
    }
    let mut pixels = Vec::with_capacity(n * n);
    for y in 0..n {
        for x in 0..n {
            pixels.push(if pattern_pixel(preset, x, y, n) {
                fg
            } else {
                bg
            });
        }
    }
    let image = egui::ColorImage {
        size: [n, n],
        source_size: egui::vec2(n as f32, n as f32),
        pixels,
    };
    let opts = egui::TextureOptions {
        magnification: egui::TextureFilter::Nearest,
        minification: egui::TextureFilter::Nearest,
        wrap_mode: egui::TextureWrapMode::Repeat,
        ..Default::default()
    };
    let handle = ctx.load_texture(format!("patt_{preset}"), image, opts);
    ctx.data_mut(|d| {
        let cache = d.get_temp_mut_or_default::<PatternTileCache>(cache_id);
        if let Some(pos) = cache
            .entries
            .iter()
            .position(|e| e.preset == preset && e.fg == fg_arr && e.bg == bg_arr)
        {
            drop(cache.entries.remove(pos));
        }
        cache.entries.push(PatternTileEntry {
            preset: preset.to_owned(),
            fg: fg_arr,
            bg: bg_arr,
            handle: handle.clone(),
        });
        while cache.entries.len() > MAX_PATTERN_TILES {
            drop(cache.entries.remove(0));
        }
    });
    (handle, n as f32)
}

/// Colour a white mesh with a linear or radial gradient laid over `rect`. `None` for any other
/// fill.
fn shade_gradient(
    ctx: &egui::Context,
    rect: Rect,
    mesh: egui::Mesh,
    style: &ResolvedFill,
    dimmed: bool,
    opacity: f32,
) -> Option<egui::Mesh> {
    let centre = rect.center();
    let max_edge = active_gradient_max_edge(ctx);
    let mesh = match style {
        ResolvedFill::Linear { angle, stops } => {
            let radians = if angle.is_finite() {
                angle.to_radians()
            } else {
                0.0
            };
            let (sin, cos) = radians.sin_cos();
            let extent = (rect.width() * cos).abs() + (rect.height() * sin).abs();
            let mut split_ts = Vec::new();
            for pair in stops.windows(2) {
                if (pair[1].position - pair[0].position).abs() <= 1e-5
                    && split_ts
                        .last()
                        .is_none_or(|&prev: &f32| (prev - pair[0].position).abs() > 1e-5)
                {
                    split_ts.push(pair[0].position);
                }
            }
            let t_at = |point: crate::shape_geometry::Pt| {
                let distance = (point.0 - centre.x) * cos + (point.1 - centre.y) * sin;
                if extent > 1e-6 {
                    0.5 + distance / extent
                } else {
                    0.5
                }
            };
            crate::shape_fill::shade_mesh_linear(
                mesh,
                max_edge,
                &split_ts,
                t_at,
                |point, tri_mid_t| {
                    let t = t_at(point);
                    apply_dim(sample_gradient_side(stops, t, tri_mid_t), dimmed, opacity)
                },
            )
        }
        ResolvedFill::Radial { center, stops } => {
            let origin = pos2(
                rect.min.x + center[0] * rect.width(),
                rect.min.y + center[1] * rect.height(),
            );
            let max_distance = [
                rect.left_top(),
                rect.right_top(),
                rect.right_bottom(),
                rect.left_bottom(),
            ]
            .iter()
            .map(|corner| {
                let dx = corner.x - origin.x;
                let dy = corner.y - origin.y;
                (dx * dx + dy * dy).sqrt()
            })
            .fold(0.0_f32, f32::max);
            crate::shape_fill::shade_mesh(mesh, max_edge, |point| {
                let dx = point.0 - origin.x;
                let dy = point.1 - origin.y;
                let t = if max_distance > 1e-6 {
                    (dx * dx + dy * dy).sqrt() / max_distance
                } else {
                    0.0
                };
                apply_dim(sample_gradient(stops, t), dimmed, opacity)
            })
        }
        ResolvedFill::Picture { .. } | ResolvedFill::Pattern { .. } => return None,
    };
    Some(mesh)
}

/// The gradient an outline is drawn with; Lite performance mode keeps its plain colour.
fn active_outline_gradient<'a>(
    ctx: &egui::Context,
    outline: &'a ResolvedOutline,
) -> Option<&'a ResolvedFill> {
    outline
        .gradient
        .as_ref()
        .filter(|_| crate::design::paint_quality(ctx).layered_effects)
}

fn build_gradient_mesh(
    ctx: &egui::Context,
    ppp: f32,
    rect: Rect,
    contours: &[Vec<crate::shape_geometry::Pt>],
    style: &ResolvedFill,
    dimmed: bool,
    opacity: f32,
) -> Option<egui::Mesh> {
    let mesh = match style {
        ResolvedFill::Linear { .. } | ResolvedFill::Radial { .. } => {
            let white = fill_contours(contours, Color32::WHITE, ppp);
            return shade_gradient(ctx, rect, white, style, dimmed, opacity);
        }
        ResolvedFill::Picture { .. } => return None,
        ResolvedFill::Pattern { preset, fg, bg } => {
            let fg = apply_dim(*fg, dimmed, opacity);
            let bg = apply_dim(*bg, dimmed, opacity);
            let (handle, tile_px) = pattern_tile_texture(ctx, preset, fg, bg);
            let mut mesh = crate::shape_fill::fill_contours_uv(contours, ppp, |point| {
                (
                    (point.0 - rect.min.x) / tile_px,
                    (point.1 - rect.min.y) / tile_px,
                )
            });
            mesh.texture_id = handle.id();
            mesh
        }
    };
    Some(mesh)
}

pub(super) fn paint_gradient_contours(
    painter: &Painter,
    rect: Rect,
    contours: &[Vec<crate::shape_geometry::Pt>],
    style: &ResolvedFill,
    dimmed: bool,
    opacity: f32,
) {
    if let Some(mesh) = build_gradient_mesh(
        painter.ctx(),
        painter.pixels_per_point(),
        rect,
        contours,
        style,
        dimmed,
        opacity,
    ) && !mesh.is_empty()
    {
        painter.add(egui::Shape::mesh(mesh));
    }
}

/// Paint a picture clipped to a shape's outline. Returns false when the picture
/// cannot be drawn, so the caller can fall back to the solid fill.
#[allow(clippy::too_many_arguments)]
pub(super) fn paint_picture_fill(
    painter: &Painter,
    rect: Rect,
    kind: ShapeKind,
    adjust: &[f32],
    src: &str,
    tile: bool,
    cover: bool,
    window: Rect,
    tile_scale: [f32; 2],
    scale: f32,
    dimmed: bool,
    opacity: f32,
    media: &mut Option<(&mut MediaCache, &dyn MediaSource)>,
    picture_adjust: Option<&crate::picture_adjust::PixelAdjust>,
    fx: Option<&super::picture_fx::PictureFx>,
) -> bool {
    let Some(contours) = screen_contours(rect, kind, adjust, painter.pixels_per_point()) else {
        return false;
    };
    paint_picture_contours(
        painter,
        rect,
        &contours,
        src,
        tile,
        cover,
        window,
        tile_scale,
        scale,
        dimmed,
        opacity,
        media,
        picture_adjust,
        fx,
    )
}

/// The part of a picture a shape shows. `window` is the kept part of the source as UV
/// fractions (the whole source, or a crop). With `cover` the window is cut in the middle
/// so its proportions match the shape's; without it the window is stretched.
///
/// Returns the whole source window when a size or the window cannot be used.
#[must_use]
pub fn picture_uv_window(
    window: Rect,
    tex_size: (f32, f32),
    shape_size: (f32, f32),
    cover: bool,
) -> Rect {
    let finite = |v: f32| v.is_finite() && v > 0.0;
    let window_ok = [window.min.x, window.min.y, window.max.x, window.max.y]
        .iter()
        .all(|v| v.is_finite())
        && window.width() > 0.0
        && window.height() > 0.0;
    if !window_ok {
        return FULL_UV;
    }
    if !cover
        || !(finite(tex_size.0)
            && finite(tex_size.1)
            && finite(shape_size.0)
            && finite(shape_size.1))
    {
        return window;
    }
    let source_aspect = (tex_size.0 * window.width()) / (tex_size.1 * window.height());
    let shape_aspect = shape_size.0 / shape_size.1;
    if source_aspect > shape_aspect {
        let kept = window.width() * shape_aspect / source_aspect;
        let x0 = window.center().x - kept * 0.5;
        Rect::from_min_max(pos2(x0, window.min.y), pos2(x0 + kept, window.max.y))
    } else {
        let kept = window.height() * source_aspect / shape_aspect;
        let y0 = window.center().y - kept * 0.5;
        Rect::from_min_max(pos2(window.min.x, y0), pos2(window.max.x, y0 + kept))
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn paint_picture_contours(
    painter: &Painter,
    rect: Rect,
    contours: &[Vec<crate::shape_geometry::Pt>],
    src: &str,
    tile: bool,
    cover: bool,
    window: Rect,
    tile_scale: [f32; 2],
    scale: f32,
    dimmed: bool,
    opacity: f32,
    media: &mut Option<(&mut MediaCache, &dyn MediaSource)>,
    picture_adjust: Option<&crate::picture_adjust::PixelAdjust>,
    fx: Option<&super::picture_fx::PictureFx>,
) -> bool {
    let Some((cache, source)) = media.as_mut() else {
        return false;
    };
    let view = if tile {
        cache.texture_tiled(painter.ctx(), src, *source)
    } else {
        let target_px = image_target_px(rect, painter.ctx().pixels_per_point());
        cache.texture_for_adjusted(painter.ctx(), src, *source, target_px, picture_adjust)
    };
    let MediaView::Ready { texture, size } = view else {
        return false;
    };
    let (tex_w, tex_h) = (size[0] as f32, size[1] as f32);
    if !(tex_w.is_finite() && tex_h.is_finite() && tex_w > 0.0 && tex_h > 0.0) {
        return false;
    }
    let window = picture_uv_window(window, (tex_w, tex_h), (rect.width(), rect.height()), cover);
    let sx = if tile_scale[0].is_finite() && tile_scale[0] > 0.0 {
        tile_scale[0]
    } else {
        1.0
    };
    let sy = if tile_scale[1].is_finite() && tile_scale[1] > 0.0 {
        tile_scale[1]
    } else {
        1.0
    };
    let tile_size = (
        (tex_w * scale * sx).max(1e-3),
        (tex_h * scale * sy).max(1e-3),
    );
    let mut mesh = fill_contours_uv(contours, painter.pixels_per_point(), |point| {
        let local_x = point.0 - rect.min.x;
        let local_y = point.1 - rect.min.y;
        if tile {
            (local_x / tile_size.0, local_y / tile_size.1)
        } else if rect.width() > 0.0 && rect.height() > 0.0 {
            (
                window.min.x + local_x / rect.width() * window.width(),
                window.min.y + local_y / rect.height() * window.height(),
            )
        } else {
            (window.min.x, window.min.y)
        }
    });
    if mesh.is_empty() {
        return false;
    }
    mesh.texture_id = texture.id();
    let tint = apply_dim(Color32::WHITE, dimmed, opacity);
    for vertex in &mut mesh.vertices {
        let coverage = vertex.color.a();
        let alpha = (u16::from(tint.a()) * u16::from(coverage) / 255) as u8;
        let [r, g, b, _] = tint.to_srgba_unmultiplied();
        vertex.color = Color32::from_rgba_unmultiplied(r, g, b, alpha);
    }
    match fx {
        Some(fx) if fx.is_active() => {
            super::picture_fx::add_picture_mesh(painter, mesh, contours, rect.max.y, fx);
        }
        _ => {
            painter.add(egui::Shape::mesh(mesh));
        }
    }
    true
}

/// Paint one shape into `rect`.
///
/// Geometry is computed for the rect's size, so details keep their proportions
/// when the frame is stretched. The mesh is clipped by the painter's existing
/// clip rect, and works the same offscreen and in the wasm player.
pub fn paint_shape(painter: &Painter, rect: Rect, kind: ShapeKind, adjust: &[f32], color: Color32) {
    paint_shape_fx(painter, rect, kind, adjust, color, None);
}

/// [`paint_shape`] with an optional soft edge and reflection (always a mesh when `fx` is active,
/// also for a plain rectangle).
pub(super) fn paint_shape_fx(
    painter: &Painter,
    rect: Rect,
    kind: ShapeKind,
    adjust: &[f32],
    color: Color32,
    fx: Option<&super::picture_fx::PictureFx>,
) {
    if color.a() == 0 {
        return;
    }
    if !shape_rect_usable(rect, kind)
        || ![rect.min.x, rect.min.y, rect.max.x, rect.max.y]
            .iter()
            .all(|value| value.is_finite())
    {
        return;
    }
    let fx_active = fx.is_some_and(super::picture_fx::PictureFx::is_active);
    if kind == ShapeKind::Rectangle && !fx_active {
        painter.rect_filled(rect, CornerRadius::ZERO, color);
        return;
    }
    let ppp = painter.pixels_per_point();
    let key = BorrowedShapeMeshKey {
        kind,
        width_bits: f32_bits(rect.width()),
        height_bits: f32_bits(rect.height()),
        ppp_bits: f32_bits(ppp),
        curve_detail: ellipse_segment_count(rect.width().max(rect.height()) * 0.5 * ppp),
        adjust,
        style: BorrowedMeshStyle::Solid(color.to_array()),
    };
    let mesh = cached_shape_mesh(painter.ctx(), &key, || {
        let contours = shape_contours_with_detail(kind, rect.width(), rect.height(), adjust, ppp);
        if contours.is_empty() {
            return egui::Mesh::default();
        }
        fill_contours(&contours, color, ppp)
    });
    paint_mesh_with_fx(painter, &mesh, rect, kind, adjust, fx);
}

/// What a gradient outline of a shape depends on beside the shape.
struct OutlineStyleKey<'a> {
    outline: &'a ResolvedOutline,
    stroke_width: f32,
    gradient: &'a ResolvedFill,
}

impl OutlineStyleKey<'_> {
    fn hash(
        &self,
        ctx: &egui::Context,
        size: egui::Vec2,
        kind: ShapeKind,
        adjust: &[f32],
        ppp: f32,
    ) -> (u64, u64) {
        let outline = self.outline;
        let shape = BorrowedShapeMeshKey {
            kind,
            width_bits: f32_bits(size.x),
            height_bits: f32_bits(size.y),
            ppp_bits: f32_bits(ppp),
            curve_detail: ellipse_segment_count(size.x.max(size.y) * 0.5 * ppp),
            adjust,
            style: BorrowedMeshStyle::Outline {
                color: outline.color.to_array(),
                width_bits: f32_bits(self.stroke_width),
                dash: dash_tag(outline.dash),
                dash_pattern: outline.dash_pattern.as_deref(),
                join: join_tag(outline.join),
                cap: cap_tag(outline.cap),
                miter_limit_bits: outline.miter_limit.map(f32_bits),
            },
        };
        let (a, b) = shape.hash128();
        let mut h = MeshHash::new();
        h.write_u64(a);
        h.write_u64(b);
        h.write_u32(f32_bits(active_gradient_max_edge(ctx)));
        match self.gradient {
            ResolvedFill::Linear { angle, stops } => BorrowedMeshStyle::Linear {
                angle_bits: f32_bits(*angle),
                stops,
                dimmed: false,
                opacity_bits: f32_bits(1.0),
            }
            .write_hash(&mut h),
            ResolvedFill::Radial { center, stops } => BorrowedMeshStyle::Radial {
                center_bits: center.map(f32_bits),
                stops,
                dimmed: false,
                opacity_bits: f32_bits(1.0),
            }
            .write_hash(&mut h),
            // An outline has no other gradients: they shade nothing.
            ResolvedFill::Picture { .. } | ResolvedFill::Pattern { .. } => h.write_u8(0),
        }
        h.finish()
    }
}

/// Paint a shape's outline into `rect`.
///
/// The band is built as a mesh with the same feather rule as the fill, so the
/// offscreen rasteriser and the wasm player draw it identically. `scale` turns
/// the slide-pixel width into screen points.
pub fn paint_outline(
    painter: &Painter,
    rect: Rect,
    kind: ShapeKind,
    adjust: &[f32],
    outline: &ResolvedOutline,
    scale: f32,
) {
    if !shape_rect_usable(rect, kind)
        || !scale.is_finite()
        || scale <= 0.0
        || ![rect.min.x, rect.min.y, rect.max.x, rect.max.y]
            .iter()
            .all(|value| value.is_finite())
    {
        return;
    }
    let stroke_width = outline.width * scale;
    let ppp = painter.pixels_per_point();
    if let Some(gradient) = active_outline_gradient(painter.ctx(), outline) {
        let spec = OutlineStyleKey {
            outline,
            stroke_width,
            gradient,
        };
        let mesh = cached_path_mesh(
            painter.ctx(),
            spec.hash(painter.ctx(), rect.size(), kind, adjust, ppp),
            || {
                let contours =
                    shape_contours_with_detail(kind, rect.width(), rect.height(), adjust, ppp);
                if contours.is_empty() {
                    return egui::Mesh::default();
                }
                let white = stroke_contours_with_join(
                    &contours,
                    Color32::WHITE,
                    stroke_width,
                    outline.dash,
                    outline.dash_pattern.as_deref(),
                    StrokeJoin::from_outline(outline.join, outline.miter_limit)
                        .with_cap(outline.cap),
                    ppp,
                );
                // The caller has already faded the stops.
                let frame = Rect::from_min_size(Pos2::ZERO, rect.size());
                shade_gradient(painter.ctx(), frame, white, gradient, false, 1.0)
                    .unwrap_or_default()
            },
        );
        paint_translated_mesh(painter, &mesh, rect.min.to_vec2());
        return;
    }
    let key = BorrowedShapeMeshKey {
        kind,
        width_bits: f32_bits(rect.width()),
        height_bits: f32_bits(rect.height()),
        ppp_bits: f32_bits(ppp),
        curve_detail: ellipse_segment_count(rect.width().max(rect.height()) * 0.5 * ppp),
        adjust,
        style: BorrowedMeshStyle::Outline {
            color: outline.color.to_array(),
            width_bits: f32_bits(stroke_width),
            dash: dash_tag(outline.dash),
            dash_pattern: outline.dash_pattern.as_deref(),
            join: join_tag(outline.join),
            cap: cap_tag(outline.cap),
            miter_limit_bits: outline.miter_limit.map(f32_bits),
        },
    };
    let mesh = cached_shape_mesh(painter.ctx(), &key, || {
        let contours = shape_contours_with_detail(kind, rect.width(), rect.height(), adjust, ppp);
        if contours.is_empty() {
            return egui::Mesh::default();
        }
        stroke_contours_with_join(
            &contours,
            outline.color,
            stroke_width,
            outline.dash,
            outline.dash_pattern.as_deref(),
            StrokeJoin::from_outline(outline.join, outline.miter_limit).with_cap(outline.cap),
            ppp,
        )
    });
    paint_translated_mesh(painter, &mesh, rect.min.to_vec2());
}

/// Stroke a polyline with the outline's dash style or pattern.
pub(super) fn paint_dashed_polyline(
    painter: &Painter,
    points: &[Pos2],
    closed: bool,
    outline: &ResolvedOutline,
    stroke: Stroke,
) {
    let points: Vec<crate::path_geometry::Pt> = points.iter().map(|p| (p.x, p.y)).collect();
    let mesh = path_mesh(
        &points,
        coursecraft_course::PathStyle::Straight,
        closed,
        None,
        coursecraft_course::LineEnd::None,
        coursecraft_course::LineEnd::None,
        &PathMeshSpec {
            color: stroke.color,
            width: stroke.width,
            dash: outline.dash,
            dash_pattern: outline.dash_pattern.clone(),
            join: StrokeJoin::from_outline(outline.join, outline.miter_limit).with_cap(outline.cap),
            fill: None,
            pixels_per_point: painter.pixels_per_point(),
            slide_scale: 1.0,
        },
    );
    if !mesh.is_empty() {
        painter.add(egui::Shape::mesh(mesh));
    }
}

/// Paint one drawn path into `screen_rect`.
#[allow(clippy::too_many_arguments)]
pub(super) fn paint_path(
    painter: &Painter,
    screen_rect: Rect,
    scale: f32,
    path: &ResolvedPath,
    dimmed: bool,
    opacity: f32,
    media: &mut Option<(&mut MediaCache, &dyn MediaSource)>,
    inner_shadows: &super::inner_shadow::InnerShadows<'_>,
) {
    if !screen_rect.is_positive()
        || !scale.is_finite()
        || scale <= 0.0
        || ![
            screen_rect.min.x,
            screen_rect.min.y,
            screen_rect.max.x,
            screen_rect.max.y,
        ]
        .iter()
        .all(|value| value.is_finite())
    {
        return;
    }
    let to_screen = |pts: &[coursecraft_course::PathPoint]| -> Vec<crate::shape_geometry::Pt> {
        pts.iter()
            .map(|point| {
                (
                    screen_rect.min.x + point.x * screen_rect.width(),
                    screen_rect.min.y + point.y * screen_rect.height(),
                )
            })
            .collect()
    };
    let points = to_screen(&path.points);
    let fill = path.fill.map(|color| apply_dim(color, dimmed, opacity));
    let (outline_color, outline_width, dash, dash_pattern, join) = match &path.outline {
        Some(outline) => (
            apply_dim(outline.color, dimmed, opacity),
            outline.width * scale,
            outline.dash,
            outline.dash_pattern.clone(),
            StrokeJoin::from_outline(outline.join, outline.miter_limit).with_cap(outline.cap),
        ),
        None => (
            Color32::TRANSPARENT,
            0.0,
            coursecraft_course::DashStyle::Solid,
            None,
            StrokeJoin::default(),
        ),
    };
    // A gradient outline is built white, then coloured over the path's frame.
    let gradient = path
        .outline
        .as_ref()
        .filter(|_| outline_color.a() > 0)
        .and_then(|outline| active_outline_gradient(painter.ctx(), outline));
    let outline_color = if gradient.is_some() {
        Color32::WHITE
    } else {
        outline_color
    };
    let add_stroke = |mesh: egui::Mesh| {
        let mesh = match gradient {
            Some(style) => shade_gradient(painter.ctx(), screen_rect, mesh, style, dimmed, opacity)
                .unwrap_or_default(),
            None => mesh,
        };
        if !mesh.is_empty() {
            painter.add(egui::Shape::mesh(mesh));
        }
    };
    // A closed path with a solid fill takes the cached route below.
    let solid_closed = path.closed && fill.is_some_and(|color| color.a() > 0);
    if path.subpaths.is_empty() && path.fill_style.is_none() && !solid_closed {
        let mesh = path_mesh(
            &points,
            path.style,
            path.closed,
            path.connector,
            path.start_end,
            path.end_end,
            &PathMeshSpec {
                color: outline_color,
                width: outline_width,
                dash,
                dash_pattern,
                join,
                fill,
                pixels_per_point: painter.pixels_per_point(),
                slide_scale: scale,
            },
        );
        add_stroke(mesh);
        return;
    }

    // Multi-subpath or styled fill path: fill all closed contours together with
    // even-odd winding so holes cut cleanly, then stroke each contour.
    let ppp = painter.pixels_per_point();
    let solid_key = fill
        .filter(|color| path.fill_style.is_none() && color.a() > 0)
        .map(|color| path_fill_key(path, screen_rect.size(), color, ppp));
    let cache = solid_key.map(|_| path_fill_cache(painter.ctx()));
    let cached = solid_key
        .zip(cache.as_ref())
        .and_then(|(key, cache)| match cache.lock() {
            Ok(mut g) => g.get(key),
            Err(poisoned) => poisoned.into_inner().get(key),
        });
    let mut fill_contours_list: Vec<Vec<crate::shape_geometry::Pt>> = Vec::new();
    if let Some(mesh) = &cached {
        paint_translated_mesh(painter, mesh, screen_rect.min.to_vec2());
    }
    // Fill the curve that is stroked, not its control points.
    if cached.is_none() && path.closed && points.len() >= 3 {
        fill_contours_list.push(crate::path_geometry::flatten_with_detail(
            &points, path.style, None, true, ppp,
        ));
    }
    for sub in path.subpaths.iter().filter(|_| cached.is_none()) {
        let sub_pts = to_screen(&sub.points);
        if sub.closed && sub_pts.len() >= 3 {
            fill_contours_list.push(crate::path_geometry::flatten_with_detail(
                &sub_pts, path.style, None, true, ppp,
            ));
        }
    }
    if !fill_contours_list.is_empty() {
        let mut drawn_style = false;
        match &path.fill_style {
            Some(ResolvedFill::Picture {
                src,
                tile,
                cover,
                tile_scale,
            }) => {
                drawn_style = paint_picture_contours(
                    painter,
                    screen_rect,
                    &fill_contours_list,
                    src,
                    *tile,
                    *cover,
                    FULL_UV,
                    *tile_scale,
                    scale,
                    dimmed,
                    opacity,
                    media,
                    None,
                    None,
                );
            }
            Some(style) => {
                paint_gradient_contours(
                    painter,
                    screen_rect,
                    &fill_contours_list,
                    style,
                    dimmed,
                    opacity,
                );
                drawn_style = true;
            }
            None => {}
        }
        if !drawn_style
            && let Some(fill_color) = fill
            && fill_color.a() > 0
        {
            let filled = fill_contours(&fill_contours_list, fill_color, painter.pixels_per_point());
            if let (Some(key), Some(cache)) = (solid_key, &cache) {
                let mut local = filled.clone();
                let origin = screen_rect.min.to_vec2();
                for vertex in &mut local.vertices {
                    vertex.pos -= origin;
                }
                match cache.lock() {
                    Ok(mut g) => g.insert(key, Arc::new(local)),
                    Err(poisoned) => poisoned.into_inner().insert(key, Arc::new(local)),
                }
            }
            if !filled.is_empty() {
                painter.add(egui::Shape::mesh(filled));
            }
        }
    }

    let has_fill = path.fill_style.is_some() || fill.is_some_and(|color| color.a() > 0);
    if has_fill && inner_shadows.any(painter.ctx()) {
        super::inner_shadow::paint_path_inner_shadows(painter, screen_rect, path, inner_shadows);
    }

    if outline_width > 0.0 && outline_color.a() > 0 {
        let mesh = path_mesh(
            &points,
            path.style,
            path.closed,
            path.connector,
            path.start_end,
            path.end_end,
            &PathMeshSpec {
                color: outline_color,
                width: outline_width,
                dash,
                dash_pattern: dash_pattern.clone(),
                join,
                fill: None,
                pixels_per_point: painter.pixels_per_point(),
                slide_scale: scale,
            },
        );
        add_stroke(mesh);
        for sub in &path.subpaths {
            let sub_pts = to_screen(&sub.points);
            let sub_mesh = path_mesh(
                &sub_pts,
                path.style,
                sub.closed,
                None,
                coursecraft_course::LineEnd::None,
                coursecraft_course::LineEnd::None,
                &PathMeshSpec {
                    color: outline_color,
                    width: outline_width,
                    dash,
                    dash_pattern: dash_pattern.clone(),
                    join,
                    fill: None,
                    pixels_per_point: painter.pixels_per_point(),
                    slide_scale: scale,
                },
            );
            add_stroke(sub_mesh);
        }
    }
}

/// Paint a flat-colour copy of a path, used for its shadow or glow silhouette.
pub(super) fn paint_path_silhouette(
    painter: &Painter,
    screen_rect: Rect,
    scale: f32,
    path: &ResolvedPath,
    color: Color32,
    extra_width: f32,
    fill_interior: bool,
) {
    if !screen_rect.is_positive() || !scale.is_finite() || scale <= 0.0 || color.a() == 0 {
        return;
    }
    let points: Vec<crate::shape_geometry::Pt> = path
        .points
        .iter()
        .map(|point| {
            (
                screen_rect.min.x + point.x * screen_rect.width(),
                screen_rect.min.y + point.y * screen_rect.height(),
            )
        })
        .collect();
    let base_width = path.outline.as_ref().map_or(2.0, |outline| outline.width);
    let width = (base_width * scale + extra_width * 2.0).max(0.5);
    let fill = fill_interior.then_some(color);
    let (dash, dash_pattern, join) = if !fill_interior && let Some(outline) = &path.outline {
        (
            outline.dash,
            outline.dash_pattern.clone(),
            StrokeJoin::from_outline(outline.join, outline.miter_limit).with_cap(outline.cap),
        )
    } else {
        (
            coursecraft_course::DashStyle::Solid,
            None,
            StrokeJoin::default(),
        )
    };
    let mesh = path_mesh(
        &points,
        path.style,
        path.closed,
        path.connector,
        path.start_end,
        path.end_end,
        &PathMeshSpec {
            color,
            width,
            dash,
            dash_pattern,
            join,
            fill,
            pixels_per_point: painter.pixels_per_point(),
            slide_scale: scale,
        },
    );
    if !mesh.is_empty() {
        painter.add(egui::Shape::mesh(mesh));
    }
}

fn is_valid_hotspot_rect(screen_rect: Rect, scale: f32) -> bool {
    screen_rect.is_positive()
        && scale.is_finite()
        && scale > 0.0
        && screen_rect.width().is_finite()
        && screen_rect.height().is_finite()
        && [
            screen_rect.min.x,
            screen_rect.min.y,
            screen_rect.max.x,
            screen_rect.max.y,
        ]
        .iter()
        .all(|v| v.is_finite())
}

fn paint_hotspot_hatch(
    painter: &Painter,
    poly: &[crate::path_geometry::Pt],
    scale: f32,
    hatch_color: Color32,
) {
    const MAX_HATCH_LINES: usize = 512;
    if poly.len() < 3 {
        return;
    }
    let (mut min_d, mut max_d) = (f32::INFINITY, f32::NEG_INFINITY);
    for &(x, y) in poly {
        let d = x - y;
        if d.is_finite() {
            min_d = min_d.min(d);
            max_d = max_d.max(d);
        }
    }
    let span = max_d - min_d;
    if !min_d.is_finite() || !max_d.is_finite() || !span.is_finite() || span <= 0.0 {
        return;
    }
    let step = (10.0 * scale).max(6.0).max(span / MAX_HATCH_LINES as f32);
    if !step.is_finite() || step <= 0.0 {
        return;
    }
    let hatch_stroke = Stroke::new((1.0 * scale).max(0.75), hatch_color);
    let first_k = ((min_d / step).floor() as i64).saturating_add(1);
    let last_k = ((max_d / step).ceil() as i64).saturating_sub(1);
    let mut xs = Vec::new();
    for k in (first_k..=last_k).take(MAX_HATCH_LINES) {
        let d = k as f32 * step;
        if !d.is_finite() {
            continue;
        }
        xs.clear();
        for i in 0..poly.len() {
            let a = poly[i];
            let b = poly[(i + 1) % poly.len()];
            let da = a.0 - a.1 - d;
            let db = b.0 - b.1 - d;
            if (da <= 0.0 && db > 0.0) || (db <= 0.0 && da > 0.0) {
                let denom = da - db;
                if denom != 0.0 && denom.is_finite() {
                    let t = da / denom;
                    let x = a.0 + t * (b.0 - a.0);
                    if x.is_finite() && (x - d).is_finite() {
                        xs.push(x);
                    }
                }
            }
        }
        xs.sort_by(f32::total_cmp);
        for pair in xs.as_chunks::<2>().0 {
            let a = pos2(pair[0], pair[0] - d);
            let b = pos2(pair[1], pair[1] - d);
            painter.line_segment([a, b], hatch_stroke);
        }
    }
}

/// Paint an authoring-only hotspot's translucent teal fill, dashed outline, and
/// clipped diagonal hatch lines.
pub fn paint_hotspot_shape(
    painter: &Painter,
    screen_rect: Rect,
    scale: f32,
    shape: coursecraft_course::HotspotObjectShape,
    points: &[coursecraft_course::PathPoint],
    dimmed: bool,
    opacity: f32,
) {
    if !is_valid_hotspot_rect(screen_rect, scale) {
        return;
    }

    let fill_color = apply_dim(
        Color32::from_rgba_unmultiplied(0x14, 0xB8, 0xA6, 46),
        dimmed,
        opacity,
    );
    let outline_color = apply_dim(Color32::from_rgb(0x0D, 0x94, 0x88), dimmed, opacity);
    let hatch_color = apply_dim(
        Color32::from_rgba_unmultiplied(0x0D, 0x94, 0x88, 96),
        dimmed,
        opacity,
    );
    let outline_width = (1.5 * scale).max(1.0);
    let rect_poly = || {
        vec![
            (screen_rect.left(), screen_rect.top()),
            (screen_rect.right(), screen_rect.top()),
            (screen_rect.right(), screen_rect.bottom()),
            (screen_rect.left(), screen_rect.bottom()),
        ]
    };

    let (poly, is_freeform_poly): (Vec<crate::path_geometry::Pt>, bool) = match shape {
        coursecraft_course::HotspotObjectShape::Rect => (rect_poly(), false),
        coursecraft_course::HotspotObjectShape::Oval => {
            let center = screen_rect.center();
            let rx = screen_rect.width() * 0.5;
            let ry = screen_rect.height() * 0.5;
            let steps = ellipse_segment_count(rx.max(ry) * painter.pixels_per_point());
            let pts = (0..steps)
                .map(|i| {
                    let angle = (i as f32 / steps as f32) * std::f32::consts::TAU;
                    (center.x + rx * angle.cos(), center.y + ry * angle.sin())
                })
                .collect();
            (pts, false)
        }
        coursecraft_course::HotspotObjectShape::Freeform => {
            let pts: Vec<crate::path_geometry::Pt> = points
                .iter()
                .filter(|p| p.x.is_finite() && p.y.is_finite())
                .filter_map(|p| {
                    let x = screen_rect.min.x + p.x * screen_rect.width();
                    let y = screen_rect.min.y + p.y * screen_rect.height();
                    (x.is_finite() && y.is_finite()).then_some((x, y))
                })
                .collect();
            if pts.len() >= 3 {
                (pts, true)
            } else {
                (rect_poly(), false)
            }
        }
    };

    match shape {
        coursecraft_course::HotspotObjectShape::Rect => {
            painter.rect_filled(screen_rect, CornerRadius::ZERO, fill_color);
        }
        coursecraft_course::HotspotObjectShape::Oval => {
            painter.add(egui::Shape::mesh(fill_contours(
                std::slice::from_ref(&poly),
                fill_color,
                painter.pixels_per_point(),
            )));
        }
        coursecraft_course::HotspotObjectShape::Freeform => {}
    }

    let freeform_fill = is_freeform_poly.then_some(fill_color);

    let mesh = path_mesh(
        &poly,
        coursecraft_course::PathStyle::Straight,
        true,
        None,
        coursecraft_course::LineEnd::None,
        coursecraft_course::LineEnd::None,
        &PathMeshSpec {
            color: outline_color,
            width: outline_width,
            dash: DashStyle::Dash,
            dash_pattern: None,
            join: StrokeJoin::default(),
            fill: freeform_fill,
            pixels_per_point: painter.pixels_per_point(),
            slide_scale: 1.0,
        },
    );
    if !mesh.is_empty() {
        painter.add(egui::Shape::mesh(mesh));
    }

    paint_hotspot_hatch(painter, &poly, scale, hatch_color);
}

/// Paint an authoring-only hotspot's compact label pill.
pub(super) fn paint_hotspot_label(
    painter: &Painter,
    screen_rect: Rect,
    scale: f32,
    label: &str,
    dimmed: bool,
    opacity: f32,
) {
    // In a thumbnail the letters could not be read, and would hide the slide.
    if !is_valid_hotspot_rect(screen_rect, scale) || scale < 0.3 {
        return;
    }
    if screen_rect.width() >= 20.0 * scale && screen_rect.height() >= 14.0 * scale {
        let text = if label.trim().is_empty() {
            "Hotspot"
        } else {
            label.trim()
        };
        let font_size = (11.0 * scale).clamp(8.0, 14.0);
        let font_id = crate::font::slide_font(painter.ctx(), true, false, font_size);
        let text_color = apply_dim(Color32::WHITE, dimmed, opacity);
        let max_text_w = (screen_rect.width() - 12.0 * scale).max(8.0);
        // A word is never broken: a hotspot too narrow for it goes without its label.
        let broken = text.split_whitespace().any(|word| {
            let width = crate::text_layout::layout_with_text_language(
                painter,
                word.to_owned(),
                font_id.clone(),
                text_color,
                f32::INFINITY,
            )
            .size()
            .x;
            width > max_text_w
        });
        if broken {
            return;
        }
        let galley = crate::text_layout::layout_with_text_language(
            painter,
            text.to_owned(),
            font_id,
            text_color,
            max_text_w,
        );
        let pad = vec2(5.0 * scale, 2.0 * scale);
        let pill_pos = screen_rect.min + vec2(4.0 * scale, 4.0 * scale);
        let pill_rect = Rect::from_min_size(pill_pos, galley.size() + pad * 2.0);
        if screen_rect.contains_rect(pill_rect) || screen_rect.width() >= pill_rect.width() {
            let pill_bg = apply_dim(
                Color32::from_rgba_unmultiplied(0x0F, 0x76, 0x6E, 220),
                dimmed,
                opacity,
            );
            painter.rect_filled(
                pill_rect,
                CornerRadius::same((4.0 * scale).round().clamp(1.0, 255.0) as u8),
                pill_bg,
            );
            painter.galley(pill_pos + pad, galley, text_color);
        }
    }
}
