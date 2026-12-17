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
