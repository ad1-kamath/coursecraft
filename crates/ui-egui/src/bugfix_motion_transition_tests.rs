//! Motion paths played with Space on the canvas, and slide transitions in Preview.

use coursecraft_course::Course;
use coursecraft_render::Hit;
use egui::{Key, Modifiers};

use crate::canvas::timeline_animated_items;
use crate::test_harness::TestHarness;

fn course(when: serde_json::Value) -> Course {
    let json = serde_json::json!({
        "schema_version": 1, "id": "mt", "title": "MT",
        "slide_size": { "w": 1000, "h": 600 },
        "scenes": [{ "id": "sc", "title": "S", "slides": [
            { "id": "sl", "title": "One", "duration_ms": 10000, "objects": [
                { "id": "a", "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                  "frame": { "x": 100, "y": 100, "w": 200, "h": 120 },
                  "motion_paths": [{
                      "id": "path1", "duration_ms": 1000, "easing": "linear",
                      "points": [{ "x": 0, "y": 0 }, { "x": 300, "y": 0 }]
                  }] }
              ],
              "triggers": [{ "when": when,
                             "action": { "action": "move_on_path", "object": "a", "path": "path1" } }]
            },
            { "id": "s2", "title": "Two", "duration_ms": 5000, "objects": [],
              "transition": { "type": "fade", "duration_ms": 1000 } }
        ] }]
    });
    Course::from_json(&json.to_string()).expect("course")
}

fn x_at(c: &Course, ms: u32) -> f32 {
    let slide = c.slide("sl").expect("slide");
    let base = coursecraft_render::compose_authoring(c, slide, None);
    timeline_animated_items(&base, slide, &[], c.slide_size, ms)
        .iter()
        .find(|i| i.hit == Hit::Object("a".into()))
        .map(|i| i.rect.min.x)
        .expect("drawn")
}

#[test]
fn a_path_started_by_a_timeline_trigger_plays_in_the_timeline_view() {
    let c = course(serde_json::json!({ "event": "timeline_starts" }));
    assert!(
        (x_at(&c, 500) - 250.0).abs() < 1.0,
        "half-way: {}",
        x_at(&c, 500)
    );
    let c = course(serde_json::json!({ "event": "timeline_reaches", "ms": 2000 }));
    assert!((x_at(&c, 1500) - 100.0).abs() < 1.0);
    assert!((x_at(&c, 2500) - 250.0).abs() < 1.0);
    let c = course(serde_json::json!({ "event": "click", "object": "a" }));
    assert!(
        (x_at(&c, 2500) - 100.0).abs() < 1.0,
        "a click needs the learner"
    );
}

#[test]
fn space_plays_after_adding_a_path_from_the_panel() {
    let mut h = TestHarness::new_with_size(
        course(serde_json::json!({ "event": "timeline_starts" })),
        (1600.0, 1400.0),
    );
    h.editor.selection.slide = "sl".into();
    h.editor.selection.object = Some("a".into());
    h.editor.ui.properties_tab = crate::properties::PropertiesTab::Animations;
    h.idle_frame();
    h.idle_frame();
    let add = h
        .scroll_right_panel_to("+ Add motion path")
        .expect("add button");
    h.click_at(add);
    h.idle_frame();
    let slide = h.editor.session.course.slide("sl").expect("slide");
    assert_eq!(slide.object("a").expect("a").0.motion_paths.len(), 2);
    h.press(Key::Space, Modifiers::NONE);
    assert!(h.editor.timeline_playback.is_playing(), "Space plays");
}

#[test]
fn going_to_a_slide_in_preview_plays_its_transition() {
    let mut h = TestHarness::new(course(serde_json::json!({ "event": "timeline_starts" })));
    h.editor.open_preview_at(None);
    h.idle_frame();
    h.idle_frame();
    let preview = h.editor.preview.as_mut().expect("preview");
    preview.handle(&coursecraft_logic::Input::Next, None);
    h.idle_frame();
    assert!(
        h.editor
            .preview
            .as_ref()
            .expect("preview")
            .view
            .transition_active()
    );
}

#[test]
fn preview_opened_on_a_slide_plays_the_transition_into_it() {
    for single in [true, false] {
        let mut h = TestHarness::new(course(serde_json::json!({ "event": "timeline_starts" })));
        if single {
            h.editor.open_preview_at(Some("s2"));
        } else {
            h.editor.open_preview_from("s2");
        }
        h.idle_frame();
        h.idle_frame();
        let active = |h: &TestHarness| {
            h.editor
                .preview
                .as_ref()
                .expect("preview")
                .view
                .transition_active()
        };
        assert!(active(&h), "single slide: {single}");
        h.advance_time(3.0);
        h.idle_frame();
        h.idle_frame();
        assert!(!active(&h), "it ends");
        h.editor.preview.as_mut().expect("preview").restart();
        h.idle_frame();
        assert!(active(&h), "replay plays it again");
    }
}

#[test]
fn a_new_path_never_starts_at_the_end_of_the_timeline() {
    let timing = coursecraft_course::Timing::default();
    let start = |playhead| crate::properties::path_start_at(playhead, &timing, 5000);
    assert_eq!(start(2000), 2000);
    assert_eq!(start(5000), 0, "where a full Play leaves the playhead");
}
