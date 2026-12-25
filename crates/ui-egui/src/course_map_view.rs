//! Course Map view math: zoom, fit and the size of the map.
//!
//! Pure functions over the cached [`CourseMap`], so they test without a window. The zoom and
//! the collapsed scenes belong to the editor state, never to `course.json`.

use crate::course_map::{MAP_COL_GAP, MAP_COL_W, MAP_PAD, scene_column_height};
use coursecraft_course::CourseMap;
use egui::{Vec2, vec2};
use std::collections::BTreeSet;

/// Smallest and largest Course Map zoom.
pub const MAP_ZOOM_MIN: f32 = 0.25;
pub const MAP_ZOOM_MAX: f32 = 2.0;
/// What a zoom button multiplies the zoom by.
pub const MAP_ZOOM_STEP: f32 = 1.25;

/// `zoom` kept in range; anything that is not a number counts as 1.
#[must_use]
pub fn clamp_zoom(zoom: f32) -> f32 {
    if zoom.is_finite() {
        zoom.clamp(MAP_ZOOM_MIN, MAP_ZOOM_MAX)
    } else {
        1.0
    }
}

/// `zoom` times `factor`, kept in range. A factor that is not a positive number changes nothing.
#[must_use]
pub fn zoom_by(zoom: f32, factor: f32) -> f32 {
    if factor.is_finite() && factor > 0.0 {
        clamp_zoom(clamp_zoom(zoom) * factor)
    } else {
        clamp_zoom(zoom)
    }
}

/// The largest zoom at which the map fits in `view`. `size_at` gives the map's size at a zoom;
/// headers and titles keep their height, so the size does not simply scale.
#[must_use]
pub fn fit_zoom(size_at: impl Fn(f32) -> Vec2, view: Vec2) -> f32 {
    let positive = |v: Vec2| v.x.is_finite() && v.y.is_finite() && v.x > 0.0 && v.y > 0.0;
    if !positive(view) || !positive(size_at(1.0)) {
        return 1.0;
    }
    let fits = |zoom: f32| {
        let size = size_at(zoom);
        size.x <= view.x && size.y <= view.y
    };
    if fits(MAP_ZOOM_MAX) {
        return MAP_ZOOM_MAX;
    }
    let (mut low, mut high) = (MAP_ZOOM_MIN, MAP_ZOOM_MAX);
    for _ in 0..16 {
        let middle = (low + high) * 0.5;
        if fits(middle) {
            low = middle;
        } else {
            high = middle;
        }
    }
    clamp_zoom(low)
}

/// Below this zoom most slide titles are cut.
const COMFORTABLE_ZOOM: f32 = 0.8;

/// The zoom a map opens at: `whole`, at which all of it is in view, when the slide titles can
/// be read there. Else larger, as far as all scenes stay in view side by side (`wide`), and
/// never so small that the titles are left out. A small course is not blown up.
#[must_use]
pub fn opening_zoom(whole: f32, wide: f32) -> f32 {
    clamp_zoom(whole)
        .max(clamp_zoom(wide).min(COMFORTABLE_ZOOM))
        .clamp(crate::course_map::TITLE_MIN_ZOOM, 1.0)
}

/// Size of the whole map at `zoom`, with the scenes in `collapsed` drawn collapsed.
#[must_use]
pub fn content_size(map: &CourseMap, collapsed: &BTreeSet<String>, zoom: f32) -> Vec2 {
    let scenes = map.scenes.len();
    let pad = MAP_PAD * 2.0 * zoom;
    if scenes == 0 {
        return vec2(pad, pad);
    }
    let width = (scenes as f32 * MAP_COL_W + scenes.saturating_sub(1) as f32 * MAP_COL_GAP) * zoom;
    let tallest = map
        .scenes
        .iter()
        .map(|scene| scene_column_height(scene, collapsed.contains(&scene.id), zoom, None))
        .fold(0.0_f32, f32::max);
    vec2(width + pad, tallest + pad)
}
