//! M110 s3: contrast is measured against what the masters draw under a slide.

use serde_json::json;

use crate::{ContrastCheck, Course, check_selection_contrast};

/// White text on a slide whose master draws a panel of `panel` under it.
fn course(panel: &str) -> Course {
    let frame = json!({ "x": 0.0, "y": 0.0, "w": 600.0, "h": 600.0 });
    let course = json!({
        "schema_version": 1, "id": "c", "title": "C",
        "slide_size": { "w": 1280, "h": 720 },
        "masters": [{ "id": "m", "title": "Master", "duration_ms": 3000, "objects": [
            { "id": "panel", "frame": frame,
              "kind": { "type": "shape", "shape": "rectangle", "fill": panel } }
        ] }],
        "scenes": [{ "id": "s1", "title": "Scene", "slides": [{
            "id": "slide1", "title": "Slide", "duration_ms": 3000, "master": "m",
            "objects": [ { "id": "words",
                "frame": { "x": 40.0, "y": 40.0, "w": 400.0, "h": 80.0 },
                "kind": { "type": "text", "text": "Words",
                          "style": { "color": "#FFFFFF", "size": 20.0 } } } ]
        }] }]
    });
    Course::from_json(&course.to_string()).unwrap_or_else(|e| panic!("{e}"))
}

fn contrast_findings(course: &Course) -> usize {
    course
        .audit()
        .findings
        .iter()
        .filter(|f| f.check == "contrast" && f.object.as_deref() == Some("words"))
        .count()
}

#[test]
fn m110_s3_text_on_a_master_panel_is_measured_against_the_panel() {
    assert_eq!(contrast_findings(&course("#101820")), 0);
    assert_eq!(contrast_findings(&course("#F4F4F4")), 1);
}

#[test]
fn m110_s3_hidden_master_graphics_are_not_behind_the_text() {
    let mut c = course("#101820");
    c.scenes[0].slides[0].hide_master_graphics = true;
    assert_eq!(contrast_findings(&c), 1);
}

#[test]
fn m110_s3_the_selection_check_sees_the_master_panel() {
    let c = course("#101820");
    let slide = c.slide("slide1").unwrap_or_else(|| panic!("slide"));
    let check: ContrastCheck = check_selection_contrast(&c, slide, "words");
    assert!(check.ratio.is_some_and(|r| r > 4.5), "{check:?}");
}
