//! Which motion paths play on a slide's timelines without the learner doing anything.
//!
//! The editor's timeline view draws a slide at a moment without running a player. A path may
//! start on the timeline by itself (`MotionPath::start_ms`) or from a trigger the timeline
//! fires; this resolves both to start times, so the view shows the paths the player plays.

use std::collections::{BTreeMap, BTreeSet};

use coursecraft_course::{Action, Event, MotionPath, MotionPathRestart, Object, Slide, SlideCue};

/// Upper bound on resolved path runs per timeline (a path may restart itself for ever).
const MAX_RUNS: usize = 1_000;

/// What happens at a moment of the walk along the timeline.
enum Moment<'a> {
    /// `object`'s path `path` is started.
    Start { object: &'a Object, path: &'a str },
    /// The run numbered `run` of `object`'s path reaches its end.
    PathEnd {
        object: &'a Object,
        path: &'a str,
        run: usize,
    },
    /// `object`'s entrance finishes.
    EntranceEnd { object: &'a Object },
}

/// Every object's motion paths as its own timeline (slide or layer) plays them, by object id:
/// one entry per start, each with its `start_ms`, ready for [`crate::timeline_path_pose`].
///
/// Counted triggers are those the timeline alone fires: `timeline_starts`,
/// `timeline_reaches`, and `animation_completes` of an entrance or of a path counted here.
/// Disabled triggers, triggers with a condition (it depends on the learner's run) and triggers
/// on another timeline than the object's are left out. An object absent from the map has no
/// trigger-started path: its own `motion_paths` are the whole story.
#[must_use]
pub fn timeline_triggered_paths(slide: &Slide) -> BTreeMap<String, Vec<MotionPath>> {
    let mut out = BTreeMap::new();
    let triggers: Vec<(&Event, &str, &str)> = slide
        .triggers
        .iter()
        .chain(slide.layers.iter().flat_map(|l| l.triggers.iter()))
        .filter(|t| !t.disabled && t.condition.is_none())
        .filter_map(|t| match &t.action {
            Action::MoveOnPath { object, path } => Some((&t.when, object.as_str(), path.as_str())),
            _ => None,
        })
        .collect();
    if triggers.is_empty() {
        return out;
    }
    walk(
        &triggers,
        None,
        &slide.objects,
        &slide.cue_points,
        slide.duration_ms,
        &mut out,
    );
    for layer in &slide.layers {
        walk(
            &triggers,
            Some(&layer.id),
            &layer.objects,
            &layer.cue_points,
            layer.duration_ms,
            &mut out,
        );
    }
    out
}

fn walk<'a>(
    triggers: &[(&'a Event, &'a str, &'a str)],
    timeline: Option<&str>,
    objects: &'a [Object],
    cues: &[SlideCue],
    duration_ms: u32,
    out: &mut BTreeMap<String, Vec<MotionPath>>,
) {
    let find = |id: &str| objects.iter().find(|o| o.id == id);
    // Keyed by time, then by the order they were queued in.
    let mut queue: BTreeMap<(u32, usize), Moment<'a>> = BTreeMap::new();
    let mut queued = 0usize;
    let mut push = |queue: &mut BTreeMap<(u32, usize), Moment<'a>>, at: u32, m: Moment<'a>| {
        queue.insert((at, queued), m);
        queued += 1;
    };

    let mut triggered: BTreeSet<&str> = BTreeSet::new();
    let mut trigger_starts: Vec<(u32, &Object, &str)> = Vec::new();
    for (when, object, path) in triggers {
        let Some(object) = find(object) else { continue };
        triggered.insert(object.id.as_str());
        let at = match when {
            Event::TimelineStarts { layer } if layer.as_deref() == timeline => Some(0),
            Event::TimelineReaches { ms, layer, cue } if layer.as_deref() == timeline => {
                let at = match cue {
                    Some(id) => cues.iter().find(|c| c.id == *id).map(|c| c.at_ms),
                    None => Some(*ms),
                };
                at.filter(|at| *at > 0 && *at <= duration_ms)
            }
            _ => None,
        };
        if let Some(at) = at {
            trigger_starts.push((at, object, path));
        }
    }
    if triggered.is_empty() {
        return;
    }
    // The objects' own `start_ms` starts are queued before the timeline trigger
    // starts, as the player starts them first and only then processes the
    // triggers a tick fires, so at one moment a trigger start wins over a
    // `start_ms` start on the same object.
    for object in objects {
        for path in &object.motion_paths {
            if let Some(at) = path.start_ms.filter(|at| *at < duration_ms) {
                push(
                    &mut queue,
                    at,
                    Moment::Start {
                        object,
                        path: &path.id,
                    },
                );
            }
        }
        // An entrance that starts after the timeline ends never plays, so its
        // completion never fires, as in the player.
        if let Some(entrance) = &object.entrance
            && object.timing.start_ms <= duration_ms
        {
            let paragraphs = entrance.custom_paragraph_starts().map_or(1, |_| {
                object
                    .kind
                    .paragraph_animation_text()
                    .map_or(1, |t| t.lines().filter(|l| !l.trim().is_empty()).count())
            });
            let at = crate::entrance_finish_ms(object, entrance, duration_ms, paragraphs);
            push(
                &mut queue,
                at.min(duration_ms),
                Moment::EntranceEnd { object },
            );
        }
    }
    for (at, object, path) in trigger_starts {
        push(&mut queue, at, Moment::Start { object, path });
    }

    let mut starts: BTreeMap<&str, Vec<MotionPath>> = BTreeMap::new();
    let mut current: BTreeMap<&str, usize> = BTreeMap::new();
    let mut finished: BTreeSet<(&str, &str)> = BTreeSet::new();
    let mut runs = 0usize;
    while let Some(((at, _), moment)) = queue.pop_first() {
        if at > duration_ms || runs >= MAX_RUNS {
            break;
        }
        let (done, done_path) = match moment {
            Moment::Start { object, path } => {
                let Some(def) = object.motion_paths.iter().find(|p| p.id == path) else {
                    continue;
                };
                // A finished `stay` path ignores further starts.
                if def.restart == MotionPathRestart::Stay
                    && finished.contains(&(object.id.as_str(), path))
                {
                    continue;
                }
                runs += 1;
                current.insert(&object.id, runs);
                starts.entry(&object.id).or_default().push(MotionPath {
                    start_ms: Some(at),
                    ..def.clone()
                });
                push(
                    &mut queue,
                    at.saturating_add(def.run_ms().max(1)),
                    Moment::PathEnd {
                        object,
                        path: &def.id,
                        run: runs,
                    },
                );
                continue;
            }
            Moment::PathEnd { object, path, run } => {
                // Another start on the object cut this run short: it never completes.
                if current.get(object.id.as_str()) != Some(&run) {
                    continue;
                }
                if object
                    .motion_paths
                    .iter()
                    .any(|p| p.id == path && !p.auto_reverse)
                {
                    finished.insert((object.id.as_str(), path));
                }
                (object, Some(path))
            }
            Moment::EntranceEnd { object } => (object, None),
        };
        for (when, object, path) in triggers {
            if let Event::AnimationCompletes {
                object: watched,
                path: watched_path,
            } = when
                && *watched == done.id
                && watched_path.as_deref() == done_path
                && let Some(object) = find(object)
            {
                push(&mut queue, at, Moment::Start { object, path });
            }
        }
    }
    for id in triggered {
        // No start was ever resolved for this object: leave it absent, so its
        // own paths stay the whole story instead of an empty list replacing them.
        if let Some(paths) = starts.remove(id)
            && !paths.is_empty()
        {
            out.insert(id.to_owned(), paths);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use coursecraft_course::Course;

    fn slide(triggers: serde_json::Value) -> Slide {
        let path = |id: &str| {
            serde_json::json!({ "id": id, "duration_ms": 1000,
                "points": [{ "x": 0, "y": 0 }, { "x": 100, "y": 0 }] })
        };
        let object = |id: &str| {
            serde_json::json!({ "id": id,
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                "frame": { "x": 0, "y": 0, "w": 10, "h": 10 },
                "motion_paths": [path("p1"), path("p2")] })
        };
        let json = serde_json::json!({
            "schema_version": 1, "id": "c", "title": "C",
            "slide_size": { "w": 1000, "h": 600 },
            "scenes": [{ "id": "sc", "title": "S", "slides": [{
                "id": "s", "title": "S", "duration_ms": 5000,
                "cue_points": [{ "id": "q", "name": "Q", "at_ms": 1500 }],
                "objects": [object("a"), object("b")],
                "layers": [{ "id": "l", "name": "L", "duration_ms": 5000,
                             "objects": [object("c")] }],
                "triggers": triggers
            }] }]
        });
        let course = Course::from_json(&json.to_string()).expect("course");
        course.slide("s").expect("slide").clone()
    }

    fn trigger(when: serde_json::Value, object: &str, path: &str) -> serde_json::Value {
        serde_json::json!({ "when": when,
            "action": { "action": "move_on_path", "object": object, "path": path } })
    }

    fn starts(s: &Slide, object: &str) -> Vec<(String, u32)> {
        timeline_triggered_paths(s)
            .remove(object)
            .unwrap_or_default()
            .into_iter()
            .map(|p| (p.id, p.start_ms.unwrap_or(u32::MAX)))
            .collect()
    }

    #[test]
    fn timeline_events_and_chained_completions_start_paths() {
        let s = slide(serde_json::json!([
            trigger(
                serde_json::json!({ "event": "timeline_reaches", "cue": "q" }),
                "a",
                "p1"
            ),
            trigger(
                serde_json::json!({ "event": "animation_completes", "object": "a", "path": "p1" }),
                "b",
                "p2"
            ),
            trigger(
                serde_json::json!({ "event": "timeline_starts", "layer": "l" }),
                "c",
                "p1"
            ),
        ]));
        assert_eq!(starts(&s, "a"), vec![("p1".to_owned(), 1500)]);
        assert_eq!(starts(&s, "b"), vec![("p2".to_owned(), 2500)]);
        assert_eq!(starts(&s, "c"), vec![("p1".to_owned(), 0)]);
    }

    #[test]
    fn learner_events_conditions_and_other_timelines_start_nothing() {
        let mut off = trigger(serde_json::json!({ "event": "timeline_starts" }), "a", "p1");
        off["disabled"] = serde_json::json!(true);
        let s = slide(serde_json::json!([
            off,
            trigger(
                serde_json::json!({ "event": "click", "object": "a" }),
                "a",
                "p1"
            ),
            trigger(serde_json::json!({ "event": "timeline_starts" }), "c", "p1"),
        ]));
        assert!(starts(&s, "a").is_empty());
        assert!(starts(&s, "c").is_empty());
    }

    #[test]
    fn a_path_that_restarts_itself_ends_the_walk() {
        let again = serde_json::json!(
            { "event": "animation_completes", "object": "a", "path": "p1" });
        let s = slide(serde_json::json!([
            trigger(serde_json::json!({ "event": "timeline_starts" }), "a", "p1"),
            trigger(again, "a", "p1"),
        ]));
        assert_eq!(starts(&s, "a").len(), 1, "a finished stay path stays");
    }
}
