//! Course map graph (L1): every way a slide can lead to another slide.
//!
//! Pure data derived from the course on each call, never stored: triggers
//! that jump or lightbox, text links, question pass/fail layer triggers
//! and the player's Next. The editor's Course map and the `course.map`
//! engine command both read this, so they can never disagree.
//!
//! Masters and templates are never in play order and never appear here.

use serde::{Deserialize, Serialize};

use crate::{
    Action, CmpOp, Condition, Course, Event, Link, Object, ObjectKind, Slide, SlideTarget,
    StateExtraKind, TextRun, Value, ValueSource,
};

/// What an edge means, for colouring and for the CLI's `kind` field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MapEdgeKind {
    /// A `jump_to_slide` trigger.
    Jump,
    /// A `lightbox_slide` trigger.
    Lightbox,
    /// A slide link in a text run.
    Link,
    /// The player's Next button, drawn only when no other edge from the
    /// same slide already reaches the next slide.
    Next,
}

impl MapEdgeKind {
    /// Stable lowercase name used in JSON and the legend.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Jump => "jump",
            Self::Lightbox => "lightbox",
            Self::Link => "link",
            Self::Next => "next",
        }
    }
}

/// One way to travel from one slide to another.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapEdge {
    /// Slide the learner is on.
    pub from: String,
    /// Slide the learner arrives on.
    pub to: String,
    pub kind: MapEdgeKind,
    /// Where the edge comes from: `slide`, `layer:<layer id>`,
    /// `button:<object id>`, `question_pass`, `question_fail`,
    /// `link:<object id>` or `player_next`.
    pub via: String,
    /// The trigger condition in words, when the edge is conditional.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<String>,
}

/// One slide in the map's scene column.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapSlide {
    pub id: String,
    pub title: String,
    /// Nothing leads here and this is not the entry slide (`start_slide` when
    /// valid, otherwise the first slide).
    pub unreachable: bool,
}

/// One scene column in the map.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapScene {
    pub id: String,
    pub title: String,
    pub slides: Vec<MapSlide>,
}

/// The whole course graph as JSON for `course.map` and the Course map.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CourseMap {
    pub scenes: Vec<MapScene>,
    pub edges: Vec<MapEdge>,
}

/// Every way a slide can lead to another, in course order.
#[must_use]
pub fn course_map(course: &Course) -> CourseMap {
    let (play_ids, edges) = build_map_edges(course);
    let unreachable = unreachable_from_edges(course, &play_ids, &edges);

    let scenes = course
        .scenes
        .iter()
        .map(|scene| MapScene {
            id: scene.id.clone(),
            title: scene.title.clone(),
            slides: scene
                .slides
                .iter()
                .map(|slide| MapSlide {
                    id: slide.id.clone(),
                    title: slide.title.clone(),
                    unreachable: unreachable.contains(&slide.id),
                })
                .collect(),
        })
        .collect();

    CourseMap { scenes, edges }
}

/// Slide ids in `course.scenes` that cannot be reached from the start slide.
pub(crate) fn unreachable_slide_ids(course: &Course) -> std::collections::HashSet<String> {
    let (play_ids, edges) = build_map_edges(course);
    unreachable_from_edges(course, &play_ids, &edges)
}

fn build_map_edges(course: &Course) -> (Vec<String>, Vec<MapEdge>) {
    let play_ids: Vec<String> = course.slides().map(|slide| slide.id.clone()).collect();
    let mut edges: Vec<MapEdge> = Vec::new();

    for (index, slide) in course.slides().enumerate() {
        collect_slide_edges(course, slide, index, &slide.id, false, &mut edges);
        if let Some(draw) = &slide.draw
            && let Some(bank) = course.bank(&draw.bank)
        {
            for bank_slide in &bank.slides {
                collect_slide_edges(course, bank_slide, index, &slide.id, true, &mut edges);
            }
        }
    }

    // The player's Next, only where no edge already reaches the next slide
    // and the slide shows navigation (its own override beats the course).
    {
        // Set lookup, not a per-slide scan of every edge: the graph stays
        // close to linear in slides plus edges even with many triggers.
        let covered: std::collections::HashSet<(String, String)> = edges
            .iter()
            .map(|edge| (edge.from.clone(), edge.to.clone()))
            .collect();
        for (index, slide) in course.slides().enumerate() {
            // Next crossing into another scene lands on that scene's start
            // slide, exactly as `resolve_target` (and the player) resolves
            // an explicit Next jump.
            let Some(next) = resolve_target(course, index, &SlideTarget::Next) else {
                continue;
            };
            let covered = covered.contains(&(slide.id.clone(), next.clone()));
            // Submit gives way to Next once the question is answered.
            let player = course.player_for(slide);
            let nav =
                player.nav_available() || (course.bar_submits(slide) && course.player.show_nav);
            if !covered && nav {
                edges.push(MapEdge {
                    from: slide.id.clone(),
                    to: next,
                    kind: MapEdgeKind::Next,
                    via: "player_next".to_owned(),
                    condition: None,
                });
            }
        }
    }

    (play_ids, edges)
}

fn collect_slide_edges(
    course: &Course,
    source_slide: &Slide,
    scene_index: usize,
    from: &str,
    scene_only: bool,
    edges: &mut Vec<MapEdge>,
) {
    let correct_layer = source_slide
        .question
        .as_ref()
        .and_then(|question| question.correct_layer.as_deref());
    let incorrect_layer = source_slide
        .question
        .as_ref()
        .and_then(|question| question.incorrect_layer.as_deref());

    let owners = std::iter::once(("", &source_slide.triggers)).chain(
        source_slide
            .layers
            .iter()
            .map(|layer| (layer.id.as_str(), &layer.triggers)),
    );
    for (layer_id, triggers) in owners {
        for trigger in triggers {
            if trigger.disabled {
                continue;
            }
            let via = edge_via(
                layer_id,
                correct_layer,
                incorrect_layer,
                source_slide,
                &trigger.when,
            );
            let condition = trigger.condition.as_ref().map(describe_condition);
            match &trigger.action {
                Action::JumpToSlide { target } => {
                    if let Some(to) = resolve_target(course, scene_index, target)
                        && (!scene_only || course.slide_index(&to).is_some())
                    {
                        edges.push(MapEdge {
                            from: from.to_owned(),
                            to,
                            kind: MapEdgeKind::Jump,
                            via,
                            condition,
                        });
                    }
                }
                Action::LightboxSlide { slide: target }
                    if if scene_only {
                        course.slide_index(target).is_some()
                    } else {
                        course.play_slide(target).is_some()
                    } =>
                {
                    edges.push(MapEdge {
                        from: from.to_owned(),
                        to: target.clone(),
                        kind: MapEdgeKind::Lightbox,
                        via,
                        condition,
                    });
                }
                _ => {}
            }
        }
    }

    let objects = source_slide
        .objects
        .iter()
        .chain(source_slide.layers.iter().flat_map(|l| l.objects.iter()));
    for object in objects {
        for to in slide_links(object, course) {
            if !scene_only || course.slide_index(&to).is_some() {
                edges.push(MapEdge {
                    from: from.to_owned(),
                    to,
                    kind: MapEdgeKind::Link,
                    via: format!("link:{}", object.id),
                    condition: None,
                });
            }
        }
    }
}

/// Reachability: BFS from entry slides (first, or `start_slide`) over
/// outgoing edges so isolated loops are still marked unreachable.
fn unreachable_from_edges(
    course: &Course,
    play_ids: &[String],
    edges: &[MapEdge],
) -> std::collections::HashSet<String> {
    let mut adjacency: std::collections::HashMap<&str, Vec<&str>> =
        std::collections::HashMap::new();
    for edge in edges {
        adjacency
            .entry(edge.from.as_str())
            .or_default()
            .push(edge.to.as_str());
    }
    let mut reachable: std::collections::HashSet<&str> = std::collections::HashSet::new();
    let mut queue: std::collections::VecDeque<&str> = std::collections::VecDeque::new();
    let seed = course
        .start_index()
        .and_then(|index| play_ids.get(index).map(String::as_str))
        .or_else(|| play_ids.first().map(String::as_str));
    if let Some(start) = seed
        && reachable.insert(start)
    {
        queue.push_back(start);
    }
    while let Some(id) = queue.pop_front() {
        if let Some(neighbors) = adjacency.get(id) {
            for &next in neighbors {
                if reachable.insert(next) {
                    queue.push_back(next);
                }
            }
        }
    }
    play_ids
        .iter()
        .filter(|id| !reachable.contains(id.as_str()))
        .cloned()
        .collect()
}

/// The scene (by course order) holding play slide `index` and that slide's id.
fn scene_of_play_index(course: &Course, index: usize) -> Option<(usize, String)> {
    let mut base = 0usize;
    for (si, scene) in course.scenes.iter().enumerate() {
        let len = scene.slides.len();
        if index < base.saturating_add(len)
            && let Some(slide) = scene.slides.get(index.saturating_sub(base))
        {
            return Some((si, slide.id.clone()));
        }
        base = base.saturating_add(len);
    }
    None
}

/// Where entering `dest_scene` from outside lands: its start slide.
fn scene_entry_slide(course: &Course, dest_scene: usize) -> Option<String> {
    course
        .scenes
        .get(dest_scene)
        .and_then(|scene| scene.start_slide_id())
        .map(str::to_owned)
}

/// Resolve a `jump_to_slide` target to a play slide id, in course order.
/// Entering a scene from outside (a scene jump, or Next crossing into
/// another scene) lands on that scene's start slide, as the player does.
/// Previous never uses the scene start rule: it is always the adjacent
/// slide in play order.
fn resolve_target(course: &Course, index: usize, target: &SlideTarget) -> Option<String> {
    match target {
        SlideTarget::Next => {
            let dest = index.saturating_add(1);
            let (dest_scene, dest_id) = scene_of_play_index(course, dest)?;
            match scene_of_play_index(course, index) {
                Some((src_scene, _)) if src_scene != dest_scene => {
                    scene_entry_slide(course, dest_scene).or(Some(dest_id))
                }
                _ => Some(dest_id),
            }
        }
        SlideTarget::Previous => {
            if index == 0 {
                None
            } else {
                let dest = index.saturating_sub(1);
                scene_of_play_index(course, dest).map(|(_, dest_id)| dest_id)
            }
        }
        SlideTarget::LastVisited => None,
        SlideTarget::Id(id) => {
            if course.play_slide(id).is_some() {
                Some(id.clone())
            } else {
                None
            }
        }
        SlideTarget::Scene(id) => course
            .scenes
            .iter()
            .find(|s| s.id == *id)
            .and_then(|s| s.start_slide_id())
            .map(str::to_owned),
    }
}

/// The `via` label for a trigger edge: a question branch layer wins, then
/// a button click, then the owning layer, then the slide itself.
fn edge_via(
    layer_id: &str,
    correct_layer: Option<&str>,
    incorrect_layer: Option<&str>,
    slide: &crate::Slide,
    when: &Event,
) -> String {
    if !layer_id.is_empty() {
        if Some(layer_id) == correct_layer {
            return "question_pass".to_owned();
        }
        if Some(layer_id) == incorrect_layer {
            return "question_fail".to_owned();
        }
    }
    if let Event::Click { object } = when
        && slide
            .object(object)
            .is_some_and(|(found, _)| matches!(found.kind, ObjectKind::Button { .. }))
    {
        return format!("button:{object}");
    }
    if layer_id.is_empty() {
        "slide".to_owned()
    } else {
        format!("layer:{layer_id}")
    }
}

/// Visit every slice of [`TextRun`]s owned by an object, including its
/// `Marker`/`Path` text and any `StateDef`/`StateExtra` text.
pub(crate) fn visit_object_runs<'a>(object: &'a Object, mut f: impl FnMut(&'a [TextRun])) {
    match &object.kind {
        ObjectKind::Text { runs, .. } | ObjectKind::Marker { runs, .. } => f(runs),
        ObjectKind::Shape {
            text: Some(shape_text),
            ..
        } => f(&shape_text.runs),
        ObjectKind::Path { path } => {
            if let Some(shape_text) = &path.text {
                f(&shape_text.runs);
            }
        }
        ObjectKind::Table { rows, .. } => {
            for row in rows {
                for cell in &row.cells {
                    f(&cell.runs);
                }
            }
        }
        _ => {}
    }
    for state in &object.states {
        if let Some(runs) = &state.runs {
            f(runs);
        }
        for extra in &state.extras {
            match &extra.kind {
                StateExtraKind::Text { runs, .. } => f(runs),
                StateExtraKind::Shape {
                    text: Some(shape_text),
                    ..
                } => f(&shape_text.runs),
                StateExtraKind::Path { path } => {
                    if let Some(shape_text) = &path.text {
                        f(&shape_text.runs);
                    }
                }
                _ => {}
            }
        }
    }
}

/// Every slide id this object's text links to, in run order.
fn slide_links(object: &Object, course: &Course) -> Vec<String> {
    let mut targets = Vec::new();
    visit_object_runs(object, |runs| {
        for run in runs {
            if let Some(Link::Slide { slide }) = &run.link
                && course.play_slide(slide).is_some()
            {
                targets.push(slide.clone());
            }
        }
    });
    targets
}

/// A trigger condition in words, for tooltips and `course.map` output.
#[must_use]
pub fn describe_condition(condition: &Condition) -> String {
    describe_condition_at(condition, 0)
}

/// Words for a condition nested `depth` deep. A tree deeper than
/// `MAX_CONDITION_DEPTH` (validation refuses it) is cut with `...`, so a
/// hostile tree built through the Rust API cannot overflow the stack (N83).
fn describe_condition_at(condition: &Condition, depth: usize) -> String {
    if depth > crate::MAX_CONDITION_DEPTH {
        return "...".to_owned();
    }
    match condition {
        Condition::All(parts) => join_conditions(parts, "AND", depth),
        Condition::Any(parts) => join_conditions(parts, "OR", depth),
        Condition::Not(inner) => format!("NOT ({})", describe_condition_at(inner, depth + 1)),
        Condition::Compare {
            variable,
            op,
            value,
        } => format!(
            "{variable} {} {}",
            match op {
                CmpOp::Eq => "=",
                CmpOp::Ne => "!=",
                CmpOp::Lt => "<",
                CmpOp::Le => "<=",
                CmpOp::Gt => ">",
                CmpOp::Ge => ">=",
                CmpOp::Contains => "contains",
                CmpOp::EqIgnoreCase => "equals (ignore case)",
                CmpOp::ContainsIgnoreCase => "contains (ignore case)",
            },
            match value {
                ValueSource::Constant(v) => describe_value(v),
                ValueSource::Variable { variable: rhs } => rhs.clone(),
                ValueSource::Random { random } => random.describe(),
            }
        ),
        Condition::ObjectState { object, state, is } => {
            if *is {
                format!("{object} is {state}")
            } else {
                format!("{object} is not {state}")
            }
        }
    }
}

fn join_conditions(parts: &[Condition], glue: &str, depth: usize) -> String {
    let described: Vec<String> = parts
        .iter()
        .map(|part| describe_condition_at(part, depth + 1))
        .collect();
    if described.len() <= 1 {
        return described.into_iter().next().unwrap_or_default();
    }
    format!("({})", described.join(&format!(" {glue} ")))
}

fn describe_value(value: &Value) -> String {
    match value {
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => {
            if n.is_finite() {
                n.to_string()
            } else {
                "0".to_owned()
            }
        }
        Value::Text(text) => format!("\"{text}\""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Action, Event, SlideTarget, Trigger};

    fn course(json: &str) -> Course {
        Course::from_json(json).expect("valid map course")
    }

    fn edges(map: &CourseMap) -> Vec<(String, String, MapEdgeKind, String)> {
        map.edges
            .iter()
            .map(|e| (e.from.clone(), e.to.clone(), e.kind, e.via.clone()))
            .collect()
    }

    #[test]
    fn jump_lightbox_link_and_layer_edges() {
        let c = course(
            r##"{
            "schema_version": 1, "id": "map1", "title": "Map",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{ "id": "sc1", "title": "Scene 1", "slides": [
              { "id": "s1", "title": "One", "duration_ms": 5000,
                "objects": [
                  { "id": "btn", "kind": { "type": "button", "label": "Go", "fill": "#2F6FEB" },
                    "frame": { "x": 0, "y": 0, "w": 100, "h": 40 } },
                  { "id": "txt", "kind": { "type": "text", "text": "Next slide",
                      "style": { "font": "Inter", "size": 24, "color": "#1F1F1F", "bold": false },
                      "runs": [{ "text": "Next slide", "link": { "type": "slide", "slide": "s3" } }] },
                    "frame": { "x": 0, "y": 60, "w": 300, "h": 40 } }
                ],
                "layers": [{ "id": "lyr", "name": "Layer", "duration_ms": 5000,
                  "triggers": [{ "when": { "event": "timeline_starts" },
                    "action": { "action": "jump_to_slide", "target": { "id": "s2" } } }] }],
                "triggers": [
                  { "when": { "event": "click", "object": "btn" },
                    "action": { "action": "jump_to_slide", "target": { "id": "s2" } } },
                  { "when": { "event": "click", "object": "btn" },
                    "action": { "action": "lightbox_slide", "slide": "s3" } }
                ] },
              { "id": "s2", "title": "Two", "duration_ms": 5000 },
              { "id": "s3", "title": "Three", "duration_ms": 5000 }
            ] }]
        }"##,
        );
        let map = course_map(&c);
        let got = edges(&map);
        assert!(
            got.contains(&(
                "s1".into(),
                "s2".into(),
                MapEdgeKind::Jump,
                "button:btn".into()
            )),
            "{got:?}"
        );
        assert!(
            got.contains(&(
                "s1".into(),
                "s3".into(),
                MapEdgeKind::Lightbox,
                "button:btn".into()
            )),
            "{got:?}"
        );
        assert!(
            got.contains(&(
                "s1".into(),
                "s3".into(),
                MapEdgeKind::Link,
                "link:txt".into()
            )),
            "{got:?}"
        );
        assert!(
            got.contains(&(
                "s1".into(),
                "s2".into(),
                MapEdgeKind::Jump,
                "layer:lyr".into()
            )),
            "{got:?}"
        );
        // No Next edge s1->s2 (a trigger already reaches s2); Next covers s2->s3.
        assert!(
            !got.contains(&(
                "s1".into(),
                "s2".into(),
                MapEdgeKind::Next,
                "player_next".into()
            )),
            "{got:?}"
        );
        assert!(
            got.contains(&(
                "s2".into(),
                "s3".into(),
                MapEdgeKind::Next,
                "player_next".into()
            )),
            "{got:?}"
        );
    }

    #[test]
    fn question_pass_and_fail_branches() {
        let c = course(
            r##"{
            "schema_version": 1, "id": "map2", "title": "Map",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{ "id": "sc1", "title": "Scene 1", "slides": [
              { "id": "q", "title": "Quiz", "duration_ms": 5000,
                "question": { "kind": "multiple_choice", "prompt": "Pick",
                  "choices": [{ "id": "a", "text": "A", "correct": true }],
                  "correct_layer": "pass", "incorrect_layer": "fail" },
                "layers": [
                  { "id": "pass", "name": "Pass", "duration_ms": 5000, "triggers": [
                    { "when": { "event": "timeline_starts" },
                      "action": { "action": "jump_to_slide", "target": { "id": "good" } } } ] },
                  { "id": "fail", "name": "Fail", "duration_ms": 5000, "triggers": [
                    { "when": { "event": "timeline_starts" },
                      "action": { "action": "jump_to_slide", "target": { "id": "bad" } } } ] }
                ] },
              { "id": "good", "title": "Good", "duration_ms": 5000 },
              { "id": "bad", "title": "Bad", "duration_ms": 5000 }
            ] }]
        }"##,
        );
        let map = course_map(&c);
        let got = edges(&map);
        assert!(
            got.contains(&(
                "q".into(),
                "good".into(),
                MapEdgeKind::Jump,
                "question_pass".into()
            )),
            "{got:?}"
        );
        assert!(
            got.contains(&(
                "q".into(),
                "bad".into(),
                MapEdgeKind::Jump,
                "question_fail".into()
            )),
            "{got:?}"
        );
    }

    #[test]
    fn conditional_edges_carry_the_condition() {
        let c = course(
            r##"{
            "schema_version": 1, "id": "map3", "title": "Map",
            "slide_size": { "w": 1280, "h": 720 },
            "variables": [{ "name": "score", "value": 0 }],
            "scenes": [{ "id": "sc1", "title": "Scene 1", "slides": [
              { "id": "s1", "title": "One", "duration_ms": 5000,
                "triggers": [{ "when": { "event": "timeline_starts" },
                  "condition": { "compare": { "variable": "score", "op": "ge", "value": 10 } },
                  "action": { "action": "jump_to_slide", "target": { "id": "s2" } } }] },
              { "id": "s2", "title": "Two", "duration_ms": 5000 }
            ] }]
        }"##,
        );
        let map = course_map(&c);
        let edge = map
            .edges
            .iter()
            .find(|e| e.from == "s1" && e.to == "s2" && e.kind == MapEdgeKind::Jump)
            .expect("conditional jump edge");
        assert_eq!(edge.condition.as_deref(), Some("score >= 10"));
    }

    #[test]
    fn relative_targets_and_missing_and_self() {
        let c = course(
            r##"{
            "schema_version": 1, "id": "map4", "title": "Map",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{ "id": "sc1", "title": "Scene 1", "slides": [
              { "id": "s1", "title": "One", "duration_ms": 5000,
                "triggers": [
                  { "when": { "event": "timeline_starts" },
                    "action": { "action": "jump_to_slide", "target": "previous" } },
                  { "when": { "event": "timeline_starts" },
                    "action": { "action": "jump_to_slide", "target": { "id": "gone" } } },
                  { "when": { "event": "timeline_starts" },
                    "action": { "action": "jump_to_slide", "target": { "id": "s1" } } }
                ] },
              { "id": "s2", "title": "Two", "duration_ms": 5000,
                "triggers": [
                  { "when": { "event": "timeline_starts" },
                    "action": { "action": "jump_to_slide", "target": "previous" } },
                  { "when": { "event": "timeline_starts" },
                    "action": { "action": "jump_to_slide", "target": "next" } }
                ] }
            ] }]
        }"##,
        );
        let map = course_map(&c);
        let got = edges(&map);
        // Previous on the first slide and a deleted target make no edge.
        assert!(
            got.contains(&("s1".into(), "s1".into(), MapEdgeKind::Jump, "slide".into())),
            "{got:?}"
        );
        assert!(
            got.contains(&("s2".into(), "s1".into(), MapEdgeKind::Jump, "slide".into())),
            "{got:?}"
        );
        // Next on the last slide makes no edge; s2's explicit next is a jump.
        assert!(
            got.contains(&("s2".into(), "s1".into(), MapEdgeKind::Jump, "slide".into())),
            "{got:?}"
        );
        assert!(
            !map.edges
                .iter()
                .any(|e| e.from == "s2" && e.kind == MapEdgeKind::Next),
            "{:?}",
            map.edges
        );
    }

    #[test]
    fn unreachable_detection() {
        let mut c = course(
            r##"{
            "schema_version": 1, "id": "map5", "title": "Map",
            "slide_size": { "w": 1280, "h": 720 },
            "player": { "show_nav": false, "show_menu": true, "show_seekbar": true },
            "scenes": [{ "id": "sc1", "title": "Scene 1", "slides": [
              { "id": "s1", "title": "One", "duration_ms": 5000 },
              { "id": "s2", "title": "Two", "duration_ms": 5000 },
              { "id": "s3", "title": "Three", "duration_ms": 5000 }
            ] }]
        }"##,
        );
        let map = course_map(&c);
        let flags: Vec<bool> = map.scenes[0].slides.iter().map(|s| s.unreachable).collect();
        assert_eq!(
            flags,
            vec![false, true, true],
            "only the first slide is reachable"
        );
        // A start_slide is the sole entry point when it names a valid scene slide.
        c.start_slide = Some("s2".to_owned());
        let map = course_map(&c);
        let flags: Vec<bool> = map.scenes[0].slides.iter().map(|s| s.unreachable).collect();
        assert_eq!(flags, vec![true, false, true]);
        // A self jump does not reach an isolated slide from entry.
        if let Some(slide) = c.scenes[0].slides.get_mut(2) {
            slide.triggers.push(Trigger {
                when: Event::TimelineStarts { layer: None },
                condition: None,
                action: Action::JumpToSlide {
                    target: SlideTarget::Id("s3".to_owned()),
                },
                disabled: false,
            });
        }
        let map = course_map(&c);
        let flags: Vec<bool> = map.scenes[0].slides.iter().map(|s| s.unreachable).collect();
        assert_eq!(flags, vec![true, false, true]);
        // A jump from reachable s2 reaches s3; s1 stays unreachable.
        if let Some(slide) = c.scenes[0].slides.get_mut(1) {
            slide.triggers.push(Trigger {
                when: Event::TimelineStarts { layer: None },
                condition: None,
                action: Action::JumpToSlide {
                    target: SlideTarget::Id("s3".to_owned()),
                },
                disabled: false,
            });
        }
        let map = course_map(&c);
        let flags: Vec<bool> = map.scenes[0].slides.iter().map(|s| s.unreachable).collect();
        assert_eq!(flags, vec![true, false, false]);
    }

    #[test]
    fn m50_s2_disabled_trigger_draws_no_edge_and_leaves_target_unreachable() {
        let mut c = course(
            r##"{
            "schema_version": 1, "id": "map_disabled", "title": "Map",
            "slide_size": { "w": 1280, "h": 720 },
            "player": { "show_nav": false, "show_menu": true, "show_seekbar": true },
            "scenes": [{ "id": "sc1", "title": "Scene 1", "slides": [
              { "id": "s1", "title": "One", "duration_ms": 5000 },
              { "id": "s2", "title": "Two", "duration_ms": 5000 }
            ] }]
        }"##,
        );
        if let Some(slide) = c.scenes[0].slides.get_mut(0) {
            slide.triggers.push(Trigger {
                when: Event::TimelineStarts { layer: None },
                condition: None,
                action: Action::JumpToSlide {
                    target: SlideTarget::Id("s2".to_owned()),
                },
                disabled: true,
            });
        }
        let map = course_map(&c);
        assert!(map.edges.is_empty(), "disabled trigger must draw no edge");
        let flags: Vec<bool> = map.scenes[0].slides.iter().map(|s| s.unreachable).collect();
        assert_eq!(flags, vec![false, true]);
    }

    #[test]
    fn m50_s2_isolated_two_slide_loop_is_unreachable() {
        let mut c = course(
            r##"{
            "schema_version": 1, "id": "map_loop", "title": "Map",
            "slide_size": { "w": 1280, "h": 720 },
            "player": { "show_nav": false, "show_menu": true, "show_seekbar": true },
            "scenes": [{ "id": "sc1", "title": "Scene 1", "slides": [
              { "id": "s1", "title": "One", "duration_ms": 5000 },
              { "id": "s2", "title": "Two", "duration_ms": 5000 },
              { "id": "s3", "title": "Three", "duration_ms": 5000 }
            ] }]
        }"##,
        );
        if let Some(slide) = c.scenes[0].slides.get_mut(1) {
            slide.triggers.push(Trigger {
                when: Event::TimelineStarts { layer: None },
                condition: None,
                action: Action::JumpToSlide {
                    target: SlideTarget::Id("s3".to_owned()),
                },
                disabled: false,
            });
        }
        if let Some(slide) = c.scenes[0].slides.get_mut(2) {
            slide.triggers.push(Trigger {
                when: Event::TimelineStarts { layer: None },
                condition: None,
                action: Action::JumpToSlide {
                    target: SlideTarget::Id("s2".to_owned()),
                },
                disabled: false,
            });
        }
        let map = course_map(&c);
        let flags: Vec<bool> = map.scenes[0].slides.iter().map(|s| s.unreachable).collect();
        assert_eq!(
            flags,
            vec![false, true, true],
            "isolated s2 <-> s3 loop must be marked unreachable"
        );
    }

    #[test]
    fn five_hundred_slides_stay_linear() {
        let mut slides = String::new();
        for i in 0..500 {
            if i > 0 {
                slides.push(',');
            }
            slides.push_str(&format!(
                r##"{{ "id": "s{i}", "title": "Slide {i}", "duration_ms": 5000 }}"##
            ));
        }
        let json = format!(
            r##"{{ "schema_version": 1, "id": "big", "title": "Big",
            "slide_size": {{ "w": 1280, "h": 720 }},
            "scenes": [{{ "id": "sc1", "title": "Scene 1", "slides": [{slides}] }}] }}"##
        );
        let c = course(&json);
        let map = course_map(&c);
        assert_eq!(map.scenes[0].slides.len(), 500);
        assert_eq!(map.edges.len(), 499, "one Next edge per slide but the last");
        assert!(map.scenes[0].slides.iter().all(|s| !s.unreachable));
    }

    #[test]
    fn five_hundred_slides_with_many_triggers_stay_linear() {
        // 500 slides, 5 jump triggers each (2500 edges) plus the player's
        // Next. The Next step is a set lookup, so this stays quick and the
        // edge counts are exact.
        const PER_SLIDE: usize = 5;
        let mut slides = String::new();
        for i in 0..500 {
            if i > 0 {
                slides.push(',');
            }
            let mut triggers = String::new();
            for t in 0..PER_SLIDE {
                if t > 0 {
                    triggers.push(',');
                }
                triggers.push_str(
                    r#"{ "when": { "event": "timeline_starts" },
                        "action": { "action": "jump_to_slide", "target": { "id": "s0" } } }"#,
                );
            }
            slides.push_str(&format!(
                r##"{{ "id": "s{i}", "title": "Slide {i}", "duration_ms": 5000,
                    "triggers": [{triggers}] }}"##
            ));
        }
        let json = format!(
            r##"{{ "schema_version": 1, "id": "big", "title": "Big",
            "slide_size": {{ "w": 1280, "h": 720 }},
            "scenes": [{{ "id": "sc1", "title": "Scene 1", "slides": [{slides}] }}] }}"##
        );
        let c = course(&json);
        let map = course_map(&c);
        assert_eq!(map.scenes[0].slides.len(), 500);
        // 500 * 5 jump edges plus 499 Next edges (no jump goes to the next
        // slide, so Next is never covered).
        assert_eq!(map.edges.len(), 500 * PER_SLIDE + 499);
        assert_eq!(
            map.edges
                .iter()
                .filter(|e| e.kind == MapEdgeKind::Next)
                .count(),
            499,
            "one Next edge per slide but the last"
        );
        assert!(map.scenes[0].slides.iter().all(|s| !s.unreachable));
    }

    #[test]
    fn describe_condition_words() {
        let all = Condition::All(vec![
            Condition::Compare {
                variable: "score".to_owned(),
                op: CmpOp::Ge,
                value: Value::Number(10.0).into(),
            },
            Condition::ObjectState {
                object: "btn".to_owned(),
                state: "selected".to_owned(),
                is: false,
            },
        ]);
        assert_eq!(
            describe_condition(&all),
            "(score >= 10 AND btn is not selected)"
        );
        // N83: a tree far deeper than the validation limit is cut, not walked.
        let mut deep = Condition::ObjectState {
            object: "o".to_owned(),
            state: "s".to_owned(),
            is: true,
        };
        for _ in 0..2000 {
            deep = Condition::Not(Box::new(deep));
        }
        assert!(describe_condition(&deep).contains("..."));
        let not = Condition::Not(Box::new(Condition::Compare {
            variable: "done".to_owned(),
            op: CmpOp::Eq,
            value: Value::Bool(true).into(),
        }));
        assert_eq!(describe_condition(&not), "NOT (done = true)");
    }

    #[test]
    fn map_serialises_to_the_cli_shape() {
        let c = course(
            r##"{
            "schema_version": 1, "id": "map6", "title": "Map",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{ "id": "sc1", "title": "Scene 1", "slides": [
              { "id": "s1", "title": "One", "duration_ms": 5000 }
            ] }]
        }"##,
        );
        let map = course_map(&c);
        let value = serde_json::to_value(&map).expect("map serialises");
        assert_eq!(value["scenes"][0]["slides"][0]["id"], "s1");
        assert_eq!(value["scenes"][0]["slides"][0]["unreachable"], false);
        assert!(value["edges"].is_array());
    }

    #[test]
    fn m53_b41_bank_draw_jump_reaches_results_slide() {
        let c = course(
            r##"{
            "schema_version": 1, "id": "map_bank", "title": "Map Bank",
            "slide_size": { "w": 1280, "h": 720 },
            "player": { "show_nav": false, "show_menu": false, "show_seekbar": false },
            "banks": [{
                "id": "bank1", "title": "Bank",
                "slides": [{
                    "id": "q1", "title": "Q1", "duration_ms": 5000,
                    "objects": [
                        { "id": "b_next", "kind": { "type": "button", "label": "Next" }, "frame": { "x": 10, "y": 10, "w": 100, "h": 40 } }
                    ],
                    "question": {
                        "kind": "multiple_choice",
                        "prompt": "Pick one",
                        "correct_layer": "pass_ly",
                        "choices": [
                            { "id": "c1", "text": "Yes", "correct": true },
                            { "id": "c2", "text": "No", "correct": false }
                        ]
                    },
                    "layers": [{
                        "id": "pass_ly", "name": "Pass", "duration_ms": 5000,
                        "triggers": [{
                            "when": { "event": "click", "object": "b_next" },
                            "action": { "action": "jump_to_slide", "target": "next" }
                        }]
                    }]
                }]
            }],
            "scenes": [{ "id": "sc1", "title": "Scene 1", "slides": [
                { "id": "draw1", "title": "Draw", "duration_ms": 5000, "draw": { "bank": "bank1", "count": 1 } },
                { "id": "results", "title": "Results", "duration_ms": 5000 }
            ] }]
        }"##,
        );
        let map = course_map(&c);
        assert!(
            map.edges
                .iter()
                .any(|e| e.from == "draw1" && e.to == "results" && e.via == "question_pass"),
            "expected edge from draw1 to results via question_pass: {:?}",
            map.edges
        );
        assert!(
            !map.scenes[0].slides[1].unreachable,
            "results slide should be reachable from bank draw"
        );
    }

    #[test]
    fn m53_b41_start_slide_marks_unreferenced_first_slide_unreachable() {
        let mut c = course(
            r##"{
            "schema_version": 1, "id": "map_start", "title": "Map Start",
            "slide_size": { "w": 1280, "h": 720 },
            "player": { "show_nav": false, "show_menu": false, "show_seekbar": false },
            "start_slide": "s2",
            "scenes": [{ "id": "sc1", "title": "Scene 1", "slides": [
                { "id": "s1", "title": "One", "duration_ms": 5000 },
                { "id": "s2", "title": "Two", "duration_ms": 5000 }
            ] }]
        }"##,
        );
        let map = course_map(&c);
        assert!(map.scenes[0].slides[0].unreachable);
        assert!(!map.scenes[0].slides[1].unreachable);

        // Invalid start_slide falls back to the first scene slide.
        c.start_slide = Some("missing".to_owned());
        let map = course_map(&c);
        assert!(!map.scenes[0].slides[0].unreachable);
        assert!(map.scenes[0].slides[1].unreachable);
    }

    #[test]
    fn scene_start_slide_seeds_reachability_and_scene_jumps_land_there() {
        let c = course(
            r##"{
            "schema_version": 1, "id": "map_scene_start", "title": "Map Scene Start",
            "slide_size": { "w": 1280, "h": 720 },
            "player": { "show_nav": false, "show_menu": false, "show_seekbar": false },
            "scenes": [
                { "id": "sc1", "title": "Scene 1", "start_slide": "s2", "slides": [
                    { "id": "s1", "title": "One", "duration_ms": 5000,
                      "objects": [{ "id": "b1", "frame": { "x": 10, "y": 10, "w": 100, "h": 40 },
                                    "kind": { "type": "button", "label": "Go", "fill": "#000000" } }],
                      "triggers": [{ "when": { "event": "click", "object": "b1" },
                                     "action": { "action": "jump_to_slide", "target": { "scene": "sc2" } } }] },
                    { "id": "s2", "title": "Two", "duration_ms": 5000 }
                ] },
                { "id": "sc2", "title": "Scene 2", "start_slide": "s4", "slides": [
                    { "id": "s3", "title": "Three", "duration_ms": 5000 },
                    { "id": "s4", "title": "Four", "duration_ms": 5000 }
                ] }
            ]
        }"##,
        );
        let map = course_map(&c);
        // No course start_slide: the first scene's start slide (s2) is the entry.
        assert!(map.scenes[0].slides[0].unreachable, "{map:?}");
        assert!(!map.scenes[0].slides[1].unreachable);
        // The jump-to-scene edge lands on sc2's start slide (s4), not its first.
        assert!(
            map.edges.iter().any(|e| e.from == "s1" && e.to == "s4"),
            "{:?}",
            map.edges
        );
    }

    #[test]
    fn previous_target_crossing_a_scene_is_the_adjacent_slide_not_the_start() {
        let mut c = course(
            r##"{
            "schema_version": 1, "id": "map_prev_adjacent", "title": "Map Previous Adjacent",
            "slide_size": { "w": 1280, "h": 720 },
            "player": { "show_nav": false, "show_menu": false, "show_seekbar": false },
            "scenes": [
                { "id": "sc1", "title": "Scene 1", "start_slide": "s1", "slides": [
                    { "id": "s1", "title": "One", "duration_ms": 5000 },
                    { "id": "s2", "title": "Two", "duration_ms": 5000 }
                ] },
                { "id": "sc2", "title": "Scene 2", "start_slide": "s4", "slides": [
                    { "id": "s3", "title": "Three", "duration_ms": 5000 },
                    { "id": "s4", "title": "Four", "duration_ms": 5000 }
                ] }
            ]
        }"##,
        );
        // Next from sc1's last slide (index 1) crosses into sc2 at its start
        // slide; Previous from sc2's first slide (index 2) is the adjacent
        // slide (sc1's last, s2), not sc1's start slide (s1).
        assert_eq!(
            resolve_target(&c, 1, &SlideTarget::Next),
            Some("s4".to_owned())
        );
        assert_eq!(
            resolve_target(&c, 2, &SlideTarget::Previous),
            Some("s2".to_owned())
        );
        // With no start slide set anywhere the same targets are adjacent:
        // Next to sc2's first slide, Previous to sc1's last slide.
        c.scenes[0].start_slide = None;
        c.scenes[1].start_slide = None;
        assert_eq!(
            resolve_target(&c, 1, &SlideTarget::Next),
            Some("s3".to_owned())
        );
        assert_eq!(
            resolve_target(&c, 2, &SlideTarget::Previous),
            Some("s2".to_owned())
        );
    }

    #[test]
    fn m53_b41_marker_path_and_state_slide_links_counted_in_map_and_guard() {
        let c = course(
            r##"{
            "schema_version": 1, "id": "map_links", "title": "Map Links",
            "slide_size": { "w": 1280, "h": 720 },
            "player": { "show_nav": false, "show_menu": false, "show_seekbar": false },
            "scenes": [{ "id": "sc1", "title": "Scene 1", "slides": [
                {
                    "id": "s1", "title": "One", "duration_ms": 5000,
                    "objects": [
                        {
                            "id": "m1",
                            "frame": { "x": 10, "y": 10, "w": 40, "h": 40 },
                            "kind": {
                                "type": "marker",
                                "body": "Go",
                                "runs": [{ "text": "Go", "link": { "type": "slide", "slide": "s2" } }]
                            }
                        },
                        {
                            "id": "p1",
                            "frame": { "x": 60, "y": 10, "w": 100, "h": 60 },
                            "kind": {
                                "type": "path",
                                "points": [{ "x": 0, "y": 0 }, { "x": 100, "y": 0 }, { "x": 100, "y": 60 }],
                                "closed": true,
                                "outline": { "color": "#000000", "width": 1 },
                                "text": {
                                    "text": "Path",
                                    "runs": [{ "text": "Path", "link": { "type": "slide", "slide": "s3" } }]
                                }
                            }
                        },
                        {
                            "id": "st1",
                            "frame": { "x": 200, "y": 10, "w": 100, "h": 40 },
                            "kind": { "type": "text", "text": "Base" },
                            "states": [{
                                "name": "hover",
                                "runs": [{ "text": "State", "link": { "type": "slide", "slide": "s4" } }],
                                "extras": [{
                                    "id": "ex1",
                                    "frame": { "x": 0, "y": 0, "w": 50, "h": 20 },
                                    "kind": {
                                        "type": "text",
                                        "text": "Extra",
                                        "runs": [{ "text": "Extra", "link": { "type": "slide", "slide": "s5" } }]
                                    }
                                }]
                            }]
                        }
                    ]
                },
                { "id": "s2", "title": "Two", "duration_ms": 5000 },
                { "id": "s3", "title": "Three", "duration_ms": 5000 },
                { "id": "s4", "title": "Four", "duration_ms": 5000 },
                { "id": "s5", "title": "Five", "duration_ms": 5000 }
            ] }]
        }"##,
        );
        let map = course_map(&c);
        for target in ["s2", "s3", "s4", "s5"] {
            assert!(
                map.edges
                    .iter()
                    .any(|e| e.from == "s1" && e.to == target && e.kind == MapEdgeKind::Link),
                "missing link edge to {target}: {:?}",
                map.edges
            );
        }
        assert!(
            map.scenes[0].slides.iter().all(|s| !s.unreachable),
            "all linked slides should be reachable: {:?}",
            map.scenes[0].slides
        );
    }

    #[test]
    fn player_next_edge_lands_on_the_next_scenes_start_slide() {
        // sc2 starts at s3; s2 itself hides navigation, so the only way
        // in is Next from s1 — which must land on s3, not s2.
        let c = course(
            r##"{
            "schema_version": 1, "id": "map-start", "title": "Map Start",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [
              { "id": "sc1", "title": "Scene 1", "slides": [
                { "id": "s1", "title": "One", "duration_ms": 5000 }
              ] },
              { "id": "sc2", "title": "Scene 2", "start_slide": "s3", "slides": [
                { "id": "s2", "title": "Two", "duration_ms": 5000,
                  "player": { "show_nav": false } },
                { "id": "s3", "title": "Three", "duration_ms": 5000 }
              ] }
            ]
        }"##,
        );
        let map = course_map(&c);
        let got = edges(&map);
        assert!(
            got.contains(&(
                "s1".into(),
                "s3".into(),
                MapEdgeKind::Next,
                "player_next".into()
            )),
            "{got:?}"
        );
        assert!(
            !got.iter().any(|(from, to, kind, _)| {
                from == "s1" && to == "s2" && *kind == MapEdgeKind::Next
            }),
            "{got:?}"
        );
        let by_id: std::collections::HashMap<&str, bool> = map
            .scenes
            .iter()
            .flat_map(|scene| scene.slides.iter())
            .map(|slide| (slide.id.as_str(), slide.unreachable))
            .collect();
        assert_eq!(by_id.get("s3"), Some(&false), "s3 is where Next lands");
        assert_eq!(by_id.get("s2"), Some(&true), "s2 is skipped by Next");

        // With an explicit Next jump on s1 the trigger edge covers the
        // landing slide, so no player_next edge is emitted at all.
        let c = course(
            r##"{
            "schema_version": 1, "id": "map-start2", "title": "Map Start 2",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [
              { "id": "sc1", "title": "Scene 1", "slides": [
                { "id": "s1", "title": "One", "duration_ms": 5000,
                  "objects": [
                    { "id": "btn", "kind": { "type": "button", "label": "Go" },
                      "frame": { "x": 0, "y": 0, "w": 100, "h": 40 } }
                  ],
                  "triggers": [
                    { "when": { "event": "click", "object": "btn" },
                      "action": { "action": "jump_to_slide", "target": "next" } }
                  ] }
              ] },
              { "id": "sc2", "title": "Scene 2", "start_slide": "s3", "slides": [
                { "id": "s2", "title": "Two", "duration_ms": 5000 },
                { "id": "s3", "title": "Three", "duration_ms": 5000 }
              ] }
            ]
        }"##,
        );
        let map = course_map(&c);
        let got = edges(&map);
        assert!(
            got.contains(&(
                "s1".into(),
                "s3".into(),
                MapEdgeKind::Jump,
                "button:btn".into()
            )),
            "{got:?}"
        );
        assert!(
            !got.iter().any(|(from, _, kind, via)| {
                from == "s1" && *kind == MapEdgeKind::Next && via == "player_next"
            }),
            "no spurious player_next edge from s1: {got:?}"
        );
    }
}
