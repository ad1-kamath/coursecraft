//! Animation preview past the playhead, motion paths that start on the timeline, and the
//! playhead line over the layer rows.

use coursecraft_course::{AnimEffect, Animation, Course, Easing};
use coursecraft_render::Hit;

use crate::anim_preview::Slot;
use crate::canvas::timeline_animated_items;
use crate::test_harness::TestHarness;

fn course() -> Course {
    let json = serde_json::json!({
        "schema_version": 1, "id": "mt", "title": "MT",
        "slide_size": { "w": 1000, "h": 600 },
        "scenes": [{ "id": "sc", "title": "S", "slides": [{
            "id": "sl", "title": "One", "duration_ms": 10000, "objects": [
                { "id": "a", "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                  "frame": { "x": 100, "y": 100, "w": 200, "h": 120 },
                  "motion_paths": [{
                      "id": "path1", "start_ms": 2000, "duration_ms": 1000, "easing": "linear",
                      "points": [{ "x": 0, "y": 0 }, { "x": 300, "y": 0 }]
                  }] }
            ] }] }]
    });
    Course::from_json(&json.to_string()).expect("course")
}

#[test]
fn preview_plays_on_the_canvas_while_the_paused_playhead_is_past_zero() {
    let mut h = TestHarness::new(course());
    h.editor.selection.slide = "sl".into();
    h.editor.selection.object = Some("a".into());
    h.editor.ui.timeline.playhead_ms = 4000;
    h.idle_frame();
    let fade = Animation {
        effect: AnimEffect::new("fade"),
        duration_ms: 1000,
        easing: Easing::Linear,
        sequence: Default::default(),
        paragraph_starts_ms: None,
    };
    h.editor
        .ui
        .anim_preview
        .play("sl", vec!["a".to_owned()], Slot::Entrance, fade);
    h.idle_frame();
    assert!(
        h.editor.ui.anim_preview.has_drawn(),
        "the canvas draws the preview instead of the paused timeline view"
    );
}

#[test]
fn the_timeline_view_moves_an_object_along_a_path_that_starts_on_the_timeline() {
    let c = course();
    let slide = c.slide("sl").expect("slide");
    let base = coursecraft_render::compose_authoring(&c, slide, None);
    let x_at = |ms: u32| {
        timeline_animated_items(&base, slide, &[], c.slide_size, ms)
            .iter()
            .find(|i| i.hit == Hit::Object("a".into()))
            .map(|i| i.rect.min.x)
    };
    let rest = x_at(1000).expect("drawn");
    let half = x_at(2500).expect("drawn");
    let end = x_at(5000).expect("drawn");
    assert!(
        (half - rest - 150.0).abs() < 1.0,
        "half-way: {rest} → {half}"
    );
    assert!(
        (end - rest - 300.0).abs() < 1.0,
        "at the end: {rest} → {end}"
    );
}

/// The playhead's upright lines, as (top, bottom).
fn playhead_lines(h: &mut TestHarness) -> Vec<(f32, f32)> {
    let accent = coursecraft_render::palette(&h.ctx).accent;
    h.frame_shapes(vec![])
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::LineSegment {
                points: [a, b],
                stroke,
            } if (a.x - b.x).abs() < 0.01 && b.y - a.y > 8.0 && stroke.color == accent => {
                Some((a.y, b.y))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn the_playhead_line_never_crosses_the_empty_timeline_hint() {
    let crossed = |h: &mut TestHarness, y: f32| {
        let lines = playhead_lines(h);
        assert!(!lines.is_empty(), "the playhead is drawn");
        lines.iter().any(|(top, bottom)| *top < y && y < *bottom)
    };
    let hint = "Objects you add appear here on the timeline.";

    let mut c = course();
    c.scenes[0].slides[0].objects.clear();
    let mut h = TestHarness::new(c);
    h.idle_frame();
    let y = h.find_text(hint).expect("the hint").y;
    assert!(!crossed(&mut h, y), "the line runs through the hint");

    // With an object the line runs over the rows again.
    let mut h = TestHarness::new(course());
    h.idle_frame();
    assert!(h.find_text(hint).is_none());
    assert!(crossed(&mut h, y), "the line covers the rows");
}
