//! Course Map view math: zoom, fit, scene card heights and the scene-to-scene branch lines.
//!
//! Pure functions over the cached [`CourseMap`], so they test without a window. The zoom and
//! the collapsed scenes belong to the editor state, never to `course.json`.

use crate::course_map::{MAP_COL_GAP, MAP_COL_W, MAP_HEADER_H, MAP_PAD, MAP_ROW_H, MAP_THUMB_H};
use coursecraft_course::{CourseMap, MapEdgeKind};
use egui::{Vec2, vec2};
use std::collections::{BTreeSet, HashMap};

/// Smallest and largest Course Map zoom.
pub const MAP_ZOOM_MIN: f32 = 0.25;
pub const MAP_ZOOM_MAX: f32 = 2.0;
/// What a zoom button multiplies the zoom by.
pub const MAP_ZOOM_STEP: f32 = 1.25;
/// Height of the "N slides" line of a collapsed scene card, before zoom.
pub const MAP_COLLAPSED_NOTE_H: f32 = 20.0;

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

/// The zoom at which `content` (its size at zoom 1) fits in `view`, kept in range.
#[must_use]
pub fn fit_zoom(content: Vec2, view: Vec2) -> f32 {
    if !(content.x.is_finite() && content.y.is_finite() && view.x.is_finite() && view.y.is_finite())
        || content.x <= 0.0
        || content.y <= 0.0
        || view.x <= 0.0
        || view.y <= 0.0
    {
        return 1.0;
    }
    clamp_zoom((view.x / content.x).min(view.y / content.y))
}

/// Height of one scene column at zoom 1: the header, then its slides or, collapsed, one
/// thumbnail and the slide count.
#[must_use]
pub fn column_height(slides: usize, collapsed: bool) -> f32 {
    let body = if collapsed {
        MAP_THUMB_H + MAP_COLLAPSED_NOTE_H
    } else if slides == 0 {
        24.0
    } else {
        slides as f32 * MAP_ROW_H
    };
    MAP_HEADER_H + 8.0 + body + 16.0
}

/// Size of the whole map at zoom 1, with the scenes in `collapsed` drawn collapsed.
#[must_use]
pub fn content_size(map: &CourseMap, collapsed: &BTreeSet<String>) -> Vec2 {
    let scenes = map.scenes.len();
    if scenes == 0 {
        return vec2(MAP_PAD * 2.0, MAP_PAD * 2.0);
    }
    let width =
        MAP_PAD * 2.0 + scenes as f32 * MAP_COL_W + scenes.saturating_sub(1) as f32 * MAP_COL_GAP;
    let tallest = map
        .scenes
        .iter()
        .map(|scene| column_height(scene.slides.len(), collapsed.contains(&scene.id)))
        .fold(0.0_f32, f32::max);
    vec2(width, tallest + MAP_PAD * 2.0)
}

/// One line between two scene cards: a trigger or the player's Next leaves the scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SceneBranch {
    /// Scene indexes into `CourseMap::scenes`.
    pub from: usize,
    pub to: usize,
    /// `Jump` (a trigger's jump to a slide or scene, or Next and Previous set by a trigger) or
    /// `Next` (the player's own Next across a scene edge).
    pub kind: MapEdgeKind,
    /// How many slide-to-slide edges the line stands for.
    pub count: usize,
}

/// The lines to draw between scene cards: edges that leave one scene for another, one line per
/// pair of scenes and kind. Lightboxes and links are left out, and so is any edge naming a slide
/// the map does not hold.
#[must_use]
pub fn scene_branches(map: &CourseMap) -> Vec<SceneBranch> {
    let mut scene_of: HashMap<&str, usize> = HashMap::new();
    for (index, scene) in map.scenes.iter().enumerate() {
        for slide in &scene.slides {
            scene_of.entry(slide.id.as_str()).or_insert(index);
        }
    }
    let mut lines: Vec<SceneBranch> = Vec::new();
    for edge in &map.edges {
        if !matches!(edge.kind, MapEdgeKind::Jump | MapEdgeKind::Next) {
            continue;
        }
        let (Some(&from), Some(&to)) = (
            scene_of.get(edge.from.as_str()),
            scene_of.get(edge.to.as_str()),
        ) else {
            continue;
        };
        if from == to {
            continue;
        }
        match lines
            .iter_mut()
            .find(|line| line.from == from && line.to == to && line.kind == edge.kind)
        {
            Some(line) => line.count += 1,
            None => lines.push(SceneBranch {
                from,
                to,
                kind: edge.kind,
                count: 1,
            }),
        }
    }
    lines
}
