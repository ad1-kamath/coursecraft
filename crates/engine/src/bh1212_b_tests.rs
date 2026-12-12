#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Part B hostile bug hunt tests for `coursecraft-engine` (commands & undo).

use crate::Session;
use coursecraft_course::ObjectKind;
use serde_json::json;

fn add_text(s: &mut Session, id: &str, text: &str) {
    s.execute(
        "object.add",
        &json!({
            "slide": "slide1",
            "id": id,
            "kind": { "type": "text", "text": text },
            "frame": { "x": 40.0, "y": 40.0, "w": 300.0, "h": 80.0 }
        }),
    )
    .expect("add text");
}

fn add_rect(s: &mut Session, id: &str, x: f32, y: f32) {
    s.execute(
        "object.add",
        &json!({
            "slide": "slide1",
            "id": id,
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
            "frame": { "x": x, "y": y, "w": 120.0, "h": 80.0 }
        }),
    )
    .expect("add rect");
}

#[test]
#[ignore = "BH-B10: text.style_range has no upper bound on font size for Text and Shape"]
fn text_style_range_rejects_absurd_font_size() {
    let mut s = Session::blank("Font Size Cap");
    add_text(&mut s, "t1", "Hello world");
    let res = s.execute(
        "text.style_range",
        &json!({
            "slide": "slide1",
            "object": "t1",
            "start": 0,
            "end": 5,
            "size": 1e30
        }),
    );
    assert!(
        res.is_err(),
        "text.style_range should reject font size 1e30 (button caps at 400.0); got: {res:?}"
    );
}

#[test]
#[ignore = "BH-B11: text.set_paragraph accepts negative and 1e30 insets on Text and Shape"]
fn text_set_paragraph_rejects_negative_and_huge_insets() {
    let mut s = Session::blank("Insets Bounds");
    add_text(&mut s, "t1", "Hello");
    let res = s.execute(
        "text.set_paragraph",
        &json!({
            "slide": "slide1",
            "object": "t1",
            "insets": { "left": -500.0, "right": -500.0, "top": 1e30, "bottom": 1e30 }
        }),
    );
    assert!(
        res.is_err(),
        "text.set_paragraph should reject negative/huge insets on Text (it checks them for Button); got: {res:?}"
    );
}

#[test]
#[ignore = "BH-B8: object.duplicate on 1 group member creates a 1-member group"]
fn duplicate_single_member_of_group_does_not_create_singleton_group() {
    let mut s = Session::blank("Duplicate Group Member");
    add_rect(&mut s, "r1", 20.0, 20.0);
    add_rect(&mut s, "r2", 160.0, 20.0);
    s.execute(
        "object.group",
        &json!({ "slide": "slide1", "objects": ["r1", "r2"] }),
    )
    .expect("group");

    let out = s
        .execute(
            "object.duplicate",
            &json!({ "slide": "slide1", "objects": ["r1"] }),
        )
        .expect("duplicate single member");
    let copy_id = out["id"].as_str().expect("copy id");
    let (copy, _) = s.course.slide("slide1").unwrap().object(copy_id).unwrap();
    assert!(
        copy.group.is_none(),
        "Duplicating a single member of a group must not create a 1-member group; got {:?}",
        copy.group
    );
}

#[test]
#[ignore = "BH-B8: object.duplicate on 1 interactive group member clones a 1-member Group record"]
fn duplicate_single_member_of_interactive_group_works_without_singleton_group() {
    let mut s = Session::blank("Duplicate Interactive Group Member");
    add_rect(&mut s, "r1", 20.0, 20.0);
    add_rect(&mut s, "r2", 160.0, 20.0);
    let grp = s
        .execute(
            "object.group",
            &json!({ "slide": "slide1", "objects": ["r1", "r2"] }),
        )
        .expect("group");
    let gid = grp["group"].as_str().expect("group id");
    s.execute(
        "group.set_interactive",
        &json!({ "slide": "slide1", "group": gid, "interactive": true }),
    )
    .expect("make interactive");

    let res = s.execute(
        "object.duplicate",
        &json!({ "slide": "slide1", "objects": ["r1"] }),
    );
    let out = res.expect("duplicating 1 member of an interactive group should succeed ungrouped");
    let copy_id = out["id"].as_str().expect("copy id");
    let (copy, _) = s.course.slide("slide1").unwrap().object(copy_id).unwrap();
    assert!(
        copy.group.is_none(),
        "Lone copy must not belong to a 1-member group; got {:?}",
        copy.group
    );
}

#[test]
#[ignore = "BH-B8: object.paste of 1 group member creates a 1-member group"]
fn paste_single_member_of_group_does_not_create_singleton_group() {
    let mut s = Session::blank("Paste Group Member");
    add_rect(&mut s, "r1", 20.0, 20.0);
    add_rect(&mut s, "r2", 160.0, 20.0);
    s.execute(
        "object.group",
        &json!({ "slide": "slide1", "objects": ["r1", "r2"] }),
    )
    .expect("group");

    let r1 = s
        .course
        .slide("slide1")
        .unwrap()
        .object("r1")
        .unwrap()
        .0
        .clone();
    let out = s
        .execute(
            "object.paste",
            &json!({
                "slide": "slide1",
                "source_slide": "slide1",
                "objects": [r1],
            }),
        )
        .expect("paste single group member");
    let copy_id = out["id"].as_str().expect("pasted id");
    let (copy, _) = s.course.slide("slide1").unwrap().object(copy_id).unwrap();
    assert!(
        copy.group.is_none(),
        "Pasting a single member of a group must not create a 1-member group; got {:?}",
        copy.group
    );
}

#[test]
#[ignore = "BH-B12: object.set_frame accepts 0x0 and 1e30 frames that object.paste later rejects"]
fn object_set_frame_rejects_zero_size_and_huge_coords_that_break_paste() {
    let mut s = Session::blank("Zero And Huge Frame");
    add_rect(&mut s, "r1", 20.0, 20.0);
    let zero_res = s.execute(
        "object.set_frame",
        &json!({
            "slide": "slide1",
            "object": "r1",
            "frame": { "x": 20.0, "y": 20.0, "w": 0.0, "h": 0.0 }
        }),
    );
    assert!(
        zero_res.is_err(),
        "object.set_frame should reject 0x0 frame (object.paste already rejects w <= 0 / h <= 0)"
    );

    let huge_res = s.execute(
        "object.set_frame",
        &json!({
            "slide": "slide1",
            "object": "r1",
            "frame": { "x": 1e30, "y": -1e30, "w": 100.0, "h": 50.0 }
        }),
    );
    assert!(
        huge_res.is_err(),
        "object.set_frame should reject x/y = 1e30 (object.paste rejects |x|,|y| > 100_000)"
    );
}

#[test]
#[ignore = "BH-B13: object.update accepts 100k-char shape text unlike text.set"]
fn shape_update_rejects_100k_text_like_text_set() {
    let mut s = Session::blank("Shape Huge Text");
    add_rect(&mut s, "r1", 20.0, 20.0);
    let huge = "X".repeat(100_000);
    let res = s.execute(
        "object.update",
        &json!({
            "slide": "slide1",
            "object": "r1",
            "kind": {
                "type": "shape",
                "shape": "rectangle",
                "fill": "#336699",
                "text": { "text": huge }
            }
        }),
    );
    assert!(
        res.is_err(),
        "object.update should reject a 100,000-byte shape text string (text.set caps at 4096)"
    );
}

#[test]
#[ignore = "BH-B14: variable.add accepts 100k-char text variable values"]
fn variable_add_and_set_value_reject_100k_string() {
    let mut s = Session::blank("Variable Huge Text");
    let huge = "V".repeat(100_000);
    let res = s.execute(
        "variable.add",
        &json!({
            "name": "bio",
            "kind": "text",
            "value": huge
        }),
    );
    assert!(
        res.is_err(),
        "variable.add should reject a 100,000-char string initial value"
    );
}

#[test]
#[ignore = "BH-B15: object.delete leaves a dangling question.prompt_object reference"]
fn object_delete_cleans_up_question_prompt_object_reference() {
    let mut s = Session::blank("Prompt Ref");
    add_text(&mut s, "prompt_box", "What is 2+2?");
    s.execute(
        "question.set",
        &json!({
            "slide": "slide1",
            "question": {
                "kind": "multiple_choice",
                "prompt": "What is 2+2?",
                "prompt_object": "prompt_box",
                "choices": [
                    { "id": "a", "text": "3", "correct": false },
                    { "id": "b", "text": "4", "correct": true }
                ]
            }
        }),
    )
    .expect("set question");

    s.execute(
        "object.delete",
        &json!({ "slide": "slide1", "object": "prompt_box" }),
    )
    .expect("delete prompt object");

    let q = s.course.slide("slide1").unwrap().question.as_ref().unwrap();
    assert!(
        q.prompt_object.is_none(),
        "Deleting prompt_object should clear question.prompt_object instead of leaving dangling {:?}",
        q.prompt_object
    );
}

#[test]
fn slide_set_duration_rejects_zero() {
    let mut s = Session::blank("Zero Slide Duration");
    let res = s.execute(
        "slide.set_duration",
        &json!({ "slide": "slide1", "duration_ms": 0 }),
    );
    assert!(
        res.is_err(),
        "slide.set_duration should reject 0 ms (breaks timeline rendering/division by duration)"
    );
}

#[test]
fn slide_delete_only_slide_in_scene_handled_cleanly() {
    let mut s = Session::blank("Two Scenes");
    s.execute("scene.add", &json!({ "id": "scene2", "title": "Scene 2" }))
        .expect("add scene2");
    // scene.add creates a slide in scene2; check deleting slide1 (sole slide of scene1)
    let res = s.execute("slide.delete", &json!({ "slide": "slide1" }));
    // Either it removes the empty scene or returns a clear error — let's check!
    match res {
        Ok(_) => {
            assert!(
                s.course.scenes.iter().all(|sc| !sc.slides.is_empty()),
                "slide.delete left an empty scene"
            );
        }
        Err(err) => {
            assert!(!err.to_string().is_empty());
        }
    }
}

#[test]
fn slide_size_change_with_extreme_values_and_undo() {
    let mut s = Session::blank("Resize Test");
    add_text(&mut s, "t1", "Title");
    s.execute(
        "course.set_slide_size",
        &json!({ "w": 1920, "h": 1080, "mode": "scale" }),
    )
    .expect("resize");
    assert_eq!(s.course.slide_size.w, 1920);
    s.undo().expect("undo");
    assert_eq!(s.course.slide_size.w, 1280);
}

// --- Regression guards (checked and fine) ---

#[test]
fn checked_cannot_delete_last_slide_or_in_use_variable() {
    let mut s = Session::blank("Guards");
    assert!(
        s.execute("slide.delete", &json!({ "slide": "slide1" }))
            .is_err()
    );

    s.execute(
        "variable.add",
        &json!({ "name": "score", "kind": "number", "value": 0 }),
    )
    .expect("var add");
    s.execute(
        "trigger.add",
        &json!({
            "slide": "slide1",
            "trigger": {
                "when": { "event": "timeline_starts" },
                "action": { "action": "set_variable", "variable": "score", "op": "add", "value": 1 }
            }
        }),
    )
    .expect("trigger add");
    assert!(
        s.execute("variable.delete", &json!({ "name": "score" }))
            .is_err()
    );
}

#[test]
fn checked_negative_frame_and_shape_text_roundtrip_with_undo() {
    let mut s = Session::blank("Frame Neg");
    add_rect(&mut s, "r1", 10.0, 10.0);
    assert!(
        s.execute(
            "object.set_frame",
            &json!({
                "slide": "slide1",
                "object": "r1",
                "frame": { "x": 10.0, "y": 10.0, "w": -50.0, "h": 50.0 }
            }),
        )
        .is_err()
    );

    add_text(&mut s, "t1", "Emoji 🎉 مرحبا بالعالم");
    let (obj, _) = s.course.slide("slide1").unwrap().object("t1").unwrap();
    match &obj.kind {
        ObjectKind::Text { text, .. } => assert_eq!(text, "Emoji 🎉 مرحبا بالعالم"),
        other => panic!("expected text, got {other:?}"),
    }
    s.undo().expect("undo");
    assert!(s.course.slide("slide1").unwrap().object("t1").is_none());
}
