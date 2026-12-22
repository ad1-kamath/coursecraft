//! Break-it hunt M108 Area D: text box fill contrast checks.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::{ContrastStatus, Course, check_selection_contrast};

/// A text box with an opaque black fill and white text at 20% object opacity is
/// light grey on light grey when drawn (opacity multiplies both fill and text
/// and lets the white slide show through). The contrast check measures white
/// against the unfaded black fill and reports a pass (21:1), unlike shape text,
/// which reports Unknown when the object is translucent.
#[test]
#[ignore = "M108 Part B b6: break-it hunt finding D6"]
fn hunt0191_d_text_fill_contrast_ignores_object_opacity() {
    let course = Course::from_json(
        r##"{
          "schema_version": 1, "id": "c", "title": "C",
          "slide_size": { "w": 640, "h": 360 },
          "scenes": [{ "id": "sc", "title": "S", "slides": [{
            "id": "s1", "title": "S1", "background": "#FFFFFF",
            "objects": [{
              "id": "t1", "opacity": 0.2,
              "kind": { "type": "text", "text": "Faint", "fill": "#000000",
                        "style": { "size": 20.0, "color": "#FFFFFF" } },
              "frame": { "x": 40.0, "y": 40.0, "w": 300.0, "h": 80.0 }
            }]
          }] }]
        }"##,
    )
    .expect("course");
    let slide = course.slide("s1").expect("slide");
    let check = check_selection_contrast(&course, slide, "t1");
    assert!(
        !matches!(check.status, ContrastStatus::Pass),
        "faded white-on-black text must not pass contrast: {:?} ratio {:?}",
        check.status,
        check.ratio
    );
}
