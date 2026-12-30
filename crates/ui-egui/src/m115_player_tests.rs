//! AI Settings: an empty address is an error only after its field was left.

use coursecraft_ai::{AiConfig, AiSource};
use coursecraft_course::Course;
use serde_json::json;

use crate::test_harness::TestHarness;

#[test]
fn an_empty_address_is_reported_after_the_field_is_left() {
    const ERROR: &str = "Enter the endpoint's base URL.";
    let mut h = TestHarness::new(
        Course::from_json(
            &json!({
                "schema_version": 1, "id": "c", "title": "C",
                "scenes": [{ "id": "scene1", "title": "S", "slides": [
                    { "id": "a", "title": "A" }
                ] }]
            })
            .to_string(),
        )
        .expect("course"),
    );
    h.editor.ui.ai.saved = AiConfig::default();
    h.editor.ui.ai.saved_source = AiSource::Endpoint;
    h.editor.open_ai_settings();
    h.idle_frame();
    h.idle_frame();
    assert!(h.find_text(ERROR).is_none());
    h.editor.ui.ai.left_url = true;
    h.idle_frame();
    assert!(h.find_text(ERROR).is_some());
}
