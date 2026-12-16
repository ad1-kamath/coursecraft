//! M98 s3: Regression tests for L7 in `coursecraft-ui-egui`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use coursecraft_course::Course;

use crate::layers::open_multi_layer_settings;
use crate::test_harness::TestHarness;

#[test]
fn m98_l7_multi_layer_settings_dialog_plus_standard_shows_pause_and_block_mixed() {
    let course: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m98-l7",
        "title": "L7",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "scene-1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [],
                "layers": [
                    {
                        "id": "l-dialog",
                        "name": "Dialog Layer",
                        "duration_ms": 5000,
                        "presentation": "dialog",
                        "pause_base_timeline": false,
                        "prevent_base_clicks": false
                    },
                    {
                        "id": "l-standard",
                        "name": "Standard Layer",
                        "duration_ms": 5000,
                        "presentation": "standard",
                        "pause_base_timeline": false,
                        "prevent_base_clicks": false
                    }
                ]
            }]
        }]
    }))
    .expect("valid course");

    let mut h = TestHarness::new(course);
    open_multi_layer_settings(
        &mut h.editor,
        "s1",
        &["l-dialog".to_owned(), "l-standard".to_owned()],
    );

    let settings = &h.editor.ui.layer_settings;
    assert!(settings.open.is_some());
    assert!(settings.mixed_presentation);
    assert!(settings.mixed_pause_base_timeline);
    assert!(settings.mixed_prevent_base_clicks);
}
