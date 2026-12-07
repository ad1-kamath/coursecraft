use crate::{Course, Severity};

fn course(scene_slides: serde_json::Value, banks: serde_json::Value) -> Course {
    let raw = serde_json::json!({
        "schema_version": 1,
        "id": "c-m78-validate",
        "title": "M78 validation",
        "slide_size": { "w": 1280, "h": 720 },
        "banks": banks,
        "scenes": [{ "id": "sc1", "title": "Scene", "slides": scene_slides }]
    });
    Course::from_json(&raw.to_string()).expect("loads")
}

fn plain_slide(id: &str) -> serde_json::Value {
    serde_json::json!({ "id": id, "title": id, "objects": [] })
}

fn bank_with(slide: serde_json::Value) -> serde_json::Value {
    serde_json::json!([{ "id": "b1", "title": "Bank", "slides": [slide] }])
}

fn bank_slide(extra: serde_json::Value) -> serde_json::Value {
    let mut slide = serde_json::json!({
        "id": "bs1", "title": "Bank slide", "objects": [],
        "question": {
            "kind": "matching", "prompt": "Match", "choices": [],
            "pairs": [{ "id": "p0", "left": "a", "right": "b" }, { "id": "p1", "left": "c", "right": "d" }]
        }
    });
    if let (Some(slide), Some(extra)) = (slide.as_object_mut(), extra.as_object()) {
        for (k, v) in extra {
            slide.insert(k.clone(), v.clone());
        }
    }
    slide
}

#[test]
fn bank_slide_next_requires_is_validated_like_scene_slides() {
    let bank = bank_with(bank_slide(serde_json::json!({
        "player": { "next_requires": { "kind": "variable", "name": "ghost" } }
    })));
    let c = course(serde_json::json!([plain_slide("s1")]), bank);
    assert!(
        c.validate()
            .iter()
            .any(|i| i.severity == Severity::Error
                && i.path == "/banks/0/slides/0/player/next_requires"),
        "{:?}",
        c.validate()
    );
    let slide = &c.banks[0].slides[0];
    let issue = c.validate_slide_errors(slide, "/banks/0/slides/0");
    assert!(
        issue.is_some_and(|i| i.path.ends_with("next_requires")),
        "single-slide validation must agree with the whole-course check"
    );
}

#[test]
fn untrimmed_state_name_is_reported() {
    let slide = serde_json::json!({
        "id": "s1", "title": "s1",
        "objects": [{
            "id": "t1", "kind": { "type": "text", "text": "x" },
            "frame": { "x": 0, "y": 0, "w": 100, "h": 40 },
            "states": [{ "name": " foo " }]
        }]
    });
    let c = course(serde_json::json!([slide]), serde_json::json!([]));
    assert!(
        c.validate()
            .iter()
            .any(|i| i.message.contains("leading or trailing space")),
        "{:?}",
        c.validate()
    );
}

#[test]
fn video_cue_ids_follow_the_id_rule() {
    let slide = serde_json::json!({
        "id": "s1", "title": "s1", "duration_ms": 5000,
        "objects": [{
            "id": "v1",
            "kind": { "type": "video", "src": "clip.mp4",
                "cues": [{ "id": "bad id!", "at_ms": 1000, "name": "A" }] },
            "frame": { "x": 0, "y": 0, "w": 320, "h": 180 }
        }]
    });
    let c = course(serde_json::json!([slide]), serde_json::json!([]));
    assert!(
        c.validate()
            .iter()
            .any(|i| i.severity == Severity::Error && i.message.contains("cue id")),
        "{:?}",
        c.validate()
    );
}

#[test]
fn slide_uids_are_unique_across_the_course() {
    let mut a = plain_slide("s1");
    let mut b = plain_slide("s2");
    a["uid"] = "11111111-1111-4111-8111-111111111111".into();
    b["uid"] = "11111111-1111-4111-8111-111111111111".into();
    let c = course(serde_json::json!([a, b]), serde_json::json!([]));
    assert!(
        c.validate()
            .iter()
            .any(|i| i.severity == Severity::Warning && i.message.contains("duplicate slide uid")),
        "{:?}",
        c.validate()
    );
    let mut ok_a = plain_slide("s1");
    let mut ok_b = plain_slide("s2");
    ok_a["uid"] = "11111111-1111-4111-8111-111111111111".into();
    ok_b["uid"] = "22222222-2222-4222-8222-222222222222".into();
    let c = course(serde_json::json!([ok_a, ok_b]), serde_json::json!([]));
    assert!(c.validate().iter().all(|i| !i.message.contains("uid")));
}
