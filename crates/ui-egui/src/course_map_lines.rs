//! Course Map lines: which ones are drawn, and where they run.
//!
//! Lines are drawn for the selected slide and the slide under the pointer, or for every slide
//! when the author asks for all of them. They leave a thumbnail at its side and run in the
//! gaps between the scene cards and in the band above them, so they never cross a thumbnail
//! or a title. The step from a slide to the next one of its scene is a short arrow between
//! the two, drawn by the map itself.
//!
//! Pure functions over the cached [`CourseMap`] and the rects of one frame.

use coursecraft_course::{CourseMap, MapEdge, MapEdgeKind};
use egui::{Pos2, Rect, pos2};
use std::collections::{BTreeSet, HashMap, HashSet};

/// Lines side by side in one gap before they share a place again.
const LANES: usize = 5;

/// One line between two slides of the map.
#[derive(Debug, Clone, PartialEq)]
pub struct MapLine<'a> {
    /// The slides whose thumbnails the line joins. For a slide hidden in a collapsed scene,
    /// the first slide of that scene.
    pub from: &'a str,
    pub to: &'a str,
    pub kind: MapEdgeKind,
    /// Every trigger behind the line has a condition.
    pub conditional: bool,
    /// The line starts or ends at a slide in focus.
    pub lit: bool,
    /// What makes the jump, in course order.
    pub edges: Vec<&'a MapEdge>,
}

/// The slides that have a way to the next slide of their scene: these get the short arrow.
#[must_use]
pub fn steps_in_scene(map: &CourseMap) -> HashSet<String> {
    let steps: HashSet<(&str, &str)> = map
        .edges
        .iter()
        .filter(|edge| is_step_kind(edge.kind))
        .map(|edge| (edge.from.as_str(), edge.to.as_str()))
        .collect();
    let mut out = HashSet::new();
    for scene in &map.scenes {
        for (slide, next) in scene.slides.iter().zip(scene.slides.iter().skip(1)) {
            if steps.contains(&(slide.id.as_str(), next.id.as_str())) {
                out.insert(slide.id.clone());
            }
        }
    }
    out
}

fn is_step_kind(kind: MapEdgeKind) -> bool {
    matches!(kind, MapEdgeKind::Jump | MapEdgeKind::Next)
}

/// The lines to draw: those that touch a slide of `focus`, or all of them. One line per pair
/// of slides and kind, however many triggers are behind it.
#[must_use]
pub fn lines<'a>(
    map: &'a CourseMap,
    collapsed: &BTreeSet<String>,
    focus: &[&str],
    all: bool,
) -> Vec<MapLine<'a>> {
    // Where each slide is seen: itself, or the first slide of its collapsed scene; with its
    // scene and place there.
    let mut seen: HashMap<&str, (&str, usize, usize)> = HashMap::new();
    for (scene_at, scene) in map.scenes.iter().enumerate() {
        let shut = collapsed.contains(&scene.id);
        for (at, slide) in scene.slides.iter().enumerate() {
            let shown = match scene.slides.first() {
                Some(first) if shut => (first.id.as_str(), scene_at, 0),
                _ => (slide.id.as_str(), scene_at, at),
            };
            seen.insert(slide.id.as_str(), shown);
        }
    }
    let focus: HashSet<&str> = focus
        .iter()
        .filter_map(|id| seen.get(id).map(|(shown, _, _)| *shown))
        .collect();

    let mut out: Vec<MapLine<'a>> = Vec::new();
    let mut place: HashMap<(&str, &str, u8), usize> = HashMap::new();
    for edge in &map.edges {
        let (Some(&(from, from_scene, from_at)), Some(&(to, to_scene, to_at))) =
            (seen.get(edge.from.as_str()), seen.get(edge.to.as_str()))
        else {
            continue;
        };
        // Two slides of one collapsed scene share a thumbnail.
        if from == to && edge.from != edge.to {
            continue;
        }
        // The next slide of the same scene has the short arrow.
        if is_step_kind(edge.kind)
            && from_scene == to_scene
            && from_at.checked_add(1) == Some(to_at)
        {
            continue;
        }
        let lit = focus.contains(from) || focus.contains(to);
        if !lit && !all {
            continue;
        }
        let conditional = edge.condition.is_some();
        let at = *place
            .entry((from, to, edge.kind as u8))
            .or_insert(out.len());
        match out.get_mut(at) {
            Some(line) => {
                line.conditional &= conditional;
                line.edges.push(edge);
            }
            None => out.push(MapLine {
                from,
                to,
                kind: edge.kind,
                conditional,
                lit,
                edges: vec![edge],
            }),
        }
    }
    // Lines in focus are drawn last, over the others.
    out.sort_by_key(|line| line.lit);
    out
}

/// A slide's place on the map: its scene's index and its thumbnail.
pub type Spot = (usize, Rect);

/// The corners of a line from `from` to `to`, in the gaps between the scene cards.
///
/// `gap` is the width between two cards and `band` the height free above them. `lane` keeps
/// lines from different slides apart; lines from one slide share it and part only near their
/// ends.
#[must_use]
pub fn route(cards: &[Rect], from: Spot, to: Spot, gap: f32, band: f32, lane: usize) -> Vec<Pos2> {
    let (from_scene, from) = from;
    let (to_scene, to) = to;
    let (Some(from_card), Some(to_card)) = (cards.get(from_scene), cards.get(to_scene)) else {
        return Vec::new();
    };
    let lane = lane % LANES;
    // -0.4 to 0.4, in steps of 0.2.
    let shift = (lane as f32 - 2.0) * 0.2;
    let y_out = from.min.y + from.height() * 0.32;
    let y_in = to.min.y + to.height() * (0.62 + shift * 0.4);
    if from_scene == to_scene {
        // Beside the thumbnails, still on the card: down on the right, up on the left.
        let down = to.min.y >= from.min.y;
        let margin = (from_card.max.x - from.max.x).max(4.0);
        let reach = margin * (0.5 + shift * 0.75);
        let (edge, x) = if down {
            (from.max.x, from.max.x + reach)
        } else {
            (from.min.x, from.min.x - reach)
        };
        return vec![
            pos2(edge, y_out),
            pos2(x, y_out),
            pos2(x, y_in),
            pos2(edge, y_in),
        ];
    }
    let right = to_scene > from_scene;
    let near = |card: &Rect, on_right: bool| {
        if on_right {
            card.max.x + gap * (0.5 + shift)
        } else {
            card.min.x - gap * (0.5 - shift)
        }
    };
    let start = pos2(if right { from.max.x } else { from.min.x }, y_out);
    let end = pos2(if right { to.min.x } else { to.max.x }, y_in);
    let x_out = near(from_card, right);
    if from_scene.abs_diff(to_scene) == 1 {
        return vec![start, pos2(x_out, y_out), pos2(x_out, y_in), end];
    }
    let x_in = near(to_card, !right);
    let top = from_card.min.y.min(to_card.min.y) - band * (0.5 - shift);
    vec![
        start,
        pos2(x_out, y_out),
        pos2(x_out, top),
        pos2(x_in, top),
        pos2(x_in, y_in),
        end,
    ]
}

/// `corners` as a path with its corners rounded by at most `radius`.
#[must_use]
pub fn rounded(corners: &[Pos2], radius: f32) -> Vec<Pos2> {
    let (Some(&first), Some(&last)) = (corners.first(), corners.last()) else {
        return Vec::new();
    };
    let mut out = vec![first];
    for three in corners.windows(3) {
        let &[before, corner, after] = three else {
            continue;
        };
        let (back, on) = (before - corner, after - corner);
        let r = radius
            .min(back.length() * 0.5)
            .min(on.length() * 0.5)
            .max(0.0);
        if r < 0.5 {
            out.push(corner);
            continue;
        }
        let (a, b) = (corner + back.normalized() * r, corner + on.normalized() * r);
        for step in 0..=4_u8 {
            let t = f32::from(step) / 4.0;
            let (p, q) = (a.lerp(corner, t), corner.lerp(b, t));
            out.push(p.lerp(q, t));
        }
    }
    out.push(last);
    out
}
