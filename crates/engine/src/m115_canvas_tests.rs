//! Motion path starts that follow the object, or stay on the slide's timeline.

use crate::Session;
use serde_json::json;

#[test]
fn a_path_on_the_object_timeline_follows_the_object_and_one_on_the_slide_timeline_stays() {
    let mut s = Session::blank("Paths");
    let id = s
        .execute(
            "object.add",
            &json!({
                "slide": "slide1",
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                "frame": { "x": 300, "y": 200, "w": 100, "h": 50 }
            }),
        )
        .expect("object")["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let mut run = |command: &str, mut params: serde_json::Value| {
        params["slide"] = json!("slide1");
        params["object"] = json!(id);
        s.execute(command, &params).expect(command);
        s.course
            .slide("slide1")
            .and_then(|slide| slide.object(&id))
            .map(|(o, _)| {
                o.motion_paths
                    .iter()
                    .map(|p| p.start_ms)
                    .collect::<Vec<_>>()
            })
            .expect("object")
    };
    run("object.update", json!({ "timing": { "start_ms": 3000 } }));
    run("object.add_motion_path", json!({ "start_ms": 3500 }));
    run(
        "object.add_motion_path",
        json!({ "start_ms": 3500, "clock": "slide" }),
    );
    run("object.add_motion_path", json!({}));
    let starts = run("object.update", json!({ "timing": { "start_ms": 1000 } }));
    assert_eq!(starts, [Some(1500), Some(3500), None]);
    // Switching the clock does not move the path in time.
    let starts = run(
        "object.update_motion_path",
        json!({ "path": "path2", "clock": "object" }),
    );
    assert_eq!(starts, [Some(1500), Some(3500), None]);
    let starts = run("object.update", json!({ "timing": { "start_ms": 2000 } }));
    assert_eq!(starts, [Some(2500), Some(4500), None]);
}
