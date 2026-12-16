//! Issue #45: each line of an unstyled button label should be centred.

use coursecraft_course::Course;
use serde_json::json;

use crate::media::{MediaFetch, MediaSource};
use crate::offscreen::{RenderOptions, render_slide_rgba};

struct NoMedia;

impl MediaSource for NoMedia {
    fn get(&self, _src: &str) -> MediaFetch {
        MediaFetch::Missing
    }
}

#[test]
fn wrapped_button_label_centres_each_line() {
    let raw = json!({
        "schema_version": 1, "id": "issue45", "title": "Button label",
        "slide_size": { "w": 480, "h": 360 },
        "scenes": [{
            "id": "sc", "title": "Scene",
            "slides": [{
                "id": "s1", "title": "Slide", "duration_ms": 10000,
                "objects": [{
                    "id": "btn",
                    "kind": {
                        "type": "button", "fill": "#182030",
                        "label": "A long label that wraps onto more lines here"
                    },
                    "frame": { "x": 100, "y": 100, "w": 240, "h": 160 }
                }]
            }]
        }]
    });
    let course = Course::from_json(&raw.to_string()).expect("valid course");
    let image = render_slide_rgba(
        &course,
        "s1",
        &RenderOptions {
            width: 480,
            ..Default::default()
        },
        &NoMedia,
    )
    .expect("slide render");

    // Skip the four-pixel border and group consecutive rows of light ink into lines.
    let mut lines = 0;
    let mut left = 340;
    let mut right = 100;
    for y in 104..256 {
        let mut has_ink = false;
        for x in 104..336 {
            let i = (y * image.width as usize + x) * 4;
            if image.pixels[i..i + 3].iter().all(|&channel| channel > 180) {
                has_ink = true;
                left = left.min(x);
                right = right.max(x);
            }
        }
        if !has_ink && left <= right {
            lines += 1;
            let gaps = (left - 100, 339 - right);
            assert!(
                gaps.0.abs_diff(gaps.1) <= 3,
                "line {lines} has left and right gaps of {gaps:?} px"
            );
            left = 340;
            right = 100;
        }
    }
    assert!(lines >= 2, "expected a wrapped label, found {lines} lines");
}
