//! Slide-flow arrows for the Scenes panel (M88 T2): where a slide's triggers can send the
//! learner, as a small, bounded list the panel draws in its left gutter.
//!
//! Pure data over the course, no egui. The edges come from the course map
//! ([`coursecraft_course::course_map`]), so the panel and the Course Map never disagree about
//! what leads where. This is a view of the course: nothing here is stored or run.
//!
//! What is kept:
//! - a `jump_to_slide` trigger (button, layer, question feedback Go to, next/previous with a
//!   condition) and a slide link in text;
//! - not the player's own Next, a lightbox, or a plain unconditional jump to the adjacent next
//!   slide (or every slide would get an arrow);
//! - an edge inside one scene becomes an [`FlowArrow`]; an edge into another scene, and an
//!   `open_url` trigger, become a [`FlowLinkTarget`] shown as a link icon on the slide's row.
//!
//! Hostile input is bounded: at most [`MAX_FLOW_ARROWS`] arrows, [`MAX_FLOW_LINKS`] links in all
//! and [`MAX_LINKS_PER_SLIDE`] per slide, whatever the course holds.

use std::collections::{HashMap, HashSet};

use coursecraft_course::{Action, Course, MapEdgeKind, course_map};

/// Most arrows drawn for one course.
pub const MAX_FLOW_ARROWS: usize = 400;
/// Most link-icon targets for one course.
pub const MAX_FLOW_LINKS: usize = 400;
/// Most link-icon targets shown for one slide.
pub const MAX_LINKS_PER_SLIDE: usize = 4;
/// Side-by-side lanes in the gutter; arrows past the last lane share it.
pub const MAX_FLOW_LANES: usize = 4;

/// An arrow from one slide to another slide of the same scene.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowArrow {
    /// Slide the learner leaves.
    pub from: String,
    /// Slide the learner arrives on.
    pub to: String,
    /// Gutter lane, `0..MAX_FLOW_LANES`; arrows whose spans overlap sit in different lanes.
    pub lane: usize,
}

/// Where a link icon leads, for its tooltip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FlowLinkTarget {
    /// A slide in another scene.
    Slide {
        scene_title: String,
        slide_title: String,
    },
    /// An address opened by an `open_url` trigger.
    Url(String),
}

/// The slide flow of a course.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SlideFlow {
    /// Same-scene arrows, in course order.
    pub arrows: Vec<FlowArrow>,
    /// Link-icon targets by the id of the slide they leave.
    pub links: HashMap<String, Vec<FlowLinkTarget>>,
    /// A cap cut something off.
    pub truncated: bool,
}

impl SlideFlow {
    /// Link-icon targets for `slide_id`.
    #[must_use]
    pub fn links_of(&self, slide_id: &str) -> &[FlowLinkTarget] {
        self.links.get(slide_id).map_or(&[], Vec::as_slice)
    }
}

/// Compute the slide flow of `course`.
#[must_use]
pub fn slide_flow(course: &Course) -> SlideFlow {
    let mut flow = SlideFlow::default();
    // slide id -> (scene index, position in the scene)
    let mut place: HashMap<&str, (usize, usize)> = HashMap::new();
    for (si, scene) in course.scenes.iter().enumerate() {
        for (pi, slide) in scene.slides.iter().enumerate() {
            place.entry(slide.id.as_str()).or_insert((si, pi));
        }
    }

    let map = course_map(course);
    let mut seen: HashSet<(&str, &str)> = HashSet::new();
    let mut link_count = 0usize;
    // (scene index, from position, to position, from id, to id)
    let mut raw: Vec<(usize, usize, usize, &str, &str)> = Vec::new();
    for edge in &map.edges {
        if !matches!(edge.kind, MapEdgeKind::Jump | MapEdgeKind::Link) || edge.from == edge.to {
            continue;
        }
        let (Some(&(fs, fp)), Some(&(ts, tp))) =
            (place.get(edge.from.as_str()), place.get(edge.to.as_str()))
        else {
            continue;
        };
        if !seen.insert((edge.from.as_str(), edge.to.as_str())) {
            continue;
        }
        if fs == ts {
            // A plain move to the adjacent next slide is the normal flow, not branching.
            if tp == fp.saturating_add(1) && edge.condition.is_none() {
                continue;
            }
            if raw.len() >= MAX_FLOW_ARROWS {
                flow.truncated = true;
                continue;
            }
            raw.push((fs, fp, tp, edge.from.as_str(), edge.to.as_str()));
        } else {
            let Some(scene) = course.scenes.get(ts) else {
                continue;
            };
            let Some(target) = scene.slides.get(tp) else {
                continue;
            };
            let target = FlowLinkTarget::Slide {
                scene_title: scene.title.clone(),
                slide_title: target.title.clone(),
            };
            push_link(&mut flow, &mut link_count, &edge.from, target);
        }
    }

    // `open_url` triggers on a slide or its layers.
    for scene in &course.scenes {
        for slide in &scene.slides {
            let owners = std::iter::once(&slide.triggers)
                .chain(slide.layers.iter().map(|layer| &layer.triggers));
            for triggers in owners {
                for trigger in triggers {
                    if trigger.disabled {
                        continue;
                    }
                    if let Action::OpenUrl { url } = &trigger.action {
                        let target = FlowLinkTarget::Url(url.clone());
                        push_link(&mut flow, &mut link_count, &slide.id, target);
                    }
                }
            }
        }
    }

    assign_lanes(&mut flow, &raw);
    flow
}

fn push_link(flow: &mut SlideFlow, count: &mut usize, from: &str, target: FlowLinkTarget) {
    if *count >= MAX_FLOW_LINKS {
        flow.truncated = true;
        return;
    }
    let entry = flow.links.entry(from.to_owned()).or_default();
    if entry.contains(&target) {
        return;
    }
    if entry.len() >= MAX_LINKS_PER_SLIDE {
        flow.truncated = true;
        return;
    }
    entry.push(target);
    *count = count.saturating_add(1);
}

/// Give each arrow a lane so that arrows with overlapping spans in one scene sit side by side.
fn assign_lanes(flow: &mut SlideFlow, raw: &[(usize, usize, usize, &str, &str)]) {
    // Per scene: the end of the last span in each lane, in position order.
    let mut order: Vec<usize> = (0..raw.len()).collect();
    order.sort_by_key(|&i| {
        let (scene, from, to, _, _) = raw[i];
        (scene, from.min(to), from.max(to), i)
    });
    let mut lane_ends: HashMap<usize, [Option<usize>; MAX_FLOW_LANES]> = HashMap::new();
    let mut lanes = vec![0usize; raw.len()];
    for i in order {
        let (scene, from, to, _, _) = raw[i];
        let (lo, hi) = (from.min(to), from.max(to));
        let ends = lane_ends.entry(scene).or_insert([None; MAX_FLOW_LANES]);
        let free = ends.iter().position(|end| end.is_none_or(|e| e < lo));
        let lane = free.unwrap_or(MAX_FLOW_LANES - 1);
        if let Some(slot) = ends.get_mut(lane) {
            *slot = Some(hi);
        }
        if let Some(l) = lanes.get_mut(i) {
            *l = lane;
        }
    }
    flow.arrows = raw
        .iter()
        .zip(lanes)
        .map(|(&(_, _, _, from, to), lane)| FlowArrow {
            from: from.to_owned(),
            to: to.to_owned(),
            lane,
        })
        .collect();
}

#[cfg(test)]
#[path = "slide_flow_tests.rs"]
mod tests;
