//! Tests for `course.fix_accessibility` and every `AuditFix` kind.

use coursecraft_course::{Course, ObjectKind, Slide};
use serde_json::{Value as Json, json};

use crate::Session;

fn session_from(v: Json) -> Session {
    let course = Course::from_json(&v.to_string()).expect("course json");
    Session::new(course)
}

fn run(s: &mut Session, id: &str, p: Json) -> Json {
    s.execute(id, &p)
        .unwrap_or_else(|e| panic!("{id} failed: {e}"))
}

fn finding_keys(course: &Course) -> Vec<(&'static str, Option<String>, Option<String>)> {
    course
        .audit()
        .findings
        .into_iter()
        .map(|f| (f.check, f.slide, f.object))
        .collect()
}

fn assert_fix_removes_only_target_and_undoes_exact_bytes(
    mut s: Session,
    check: &str,
    params: Json,
) {
    let before_bytes = s.course.to_json().expect("before json");
    let before_keys = finding_keys(&s.course);
    assert!(
        before_keys.iter().any(|(c, _, _)| *c == check),
        "expected {check} before fix, got {before_keys:?}"
    );
    let was_valid = s.is_playable();
    let steps = s.undo_len();

    let out = run(&mut s, "course.fix_accessibility", params);
    assert!(out["fixed"].as_u64().unwrap_or(0) >= 1, "out = {out}");
    assert_eq!(s.undo_len(), steps + 1, "must be one undo step");
    if was_valid {
        assert!(s.is_playable(), "course must stay valid");
    }
    let after_keys = finding_keys(&s.course);
    assert!(
        !after_keys.iter().any(|(c, _, _)| *c == check),
        "expected {check} removed, got {after_keys:?}"
    );
    for key in &after_keys {
        assert!(
            before_keys.contains(key),
            "fix for {check} added new finding {key:?}; before={before_keys:?}, after={after_keys:?}"
        );
    }

    s.undo().expect("undo");
    assert_eq!(s.course.to_json().expect("after undo json"), before_bytes);
}

#[test]
fn fix_focus_order_removes_duplicates_and_undoes() {
    let s = session_from(json!({
        "schema_version": 1, "id": "c", "title": "C",
        "scenes": [{ "id": "sc", "title": "S", "slides": [{
            "id": "s1", "title": "One",
            "objects": [
                { "id": "b1", "kind": { "type": "button", "label": "A" }, "frame": { "x": 10, "y": 10, "w": 120, "h": 40 }, "focus_order": 1 },
                { "id": "b2", "kind": { "type": "button", "label": "B" }, "frame": { "x": 10, "y": 60, "w": 120, "h": 40 }, "focus_order": 1 },
                { "id": "b3", "kind": { "type": "button", "label": "C" }, "frame": { "x": 10, "y": 110, "w": 120, "h": 40 }, "focus_order": 2 }
            ]
        }] }]
    }));
    assert_fix_removes_only_target_and_undoes_exact_bytes(s, "focus-order", json!({}));
}

#[test]
fn fix_phone_order_clears_invalid_place_and_undoes() {
    let s = session_from(json!({
        "schema_version": 1, "id": "c", "title": "C",
        "player": { "phone_layout": "column" },
        "scenes": [{ "id": "sc", "title": "S", "slides": [{
            "id": "s1", "title": "One",
            "objects": [
                { "id": "t1", "kind": { "type": "text", "text": "Hello" }, "frame": { "x": 10, "y": 10, "w": 200, "h": 40 }, "phone": { "order": 1200 } },
                { "id": "t2", "kind": { "type": "text", "text": "World" }, "frame": { "x": 10, "y": 60, "w": 200, "h": 40 }, "phone": { "order": 0, "keep_with_next": true } }
            ]
        }] }]
    }));
    assert_fix_removes_only_target_and_undoes_exact_bytes(
        Session::new(s.course.clone()),
        "phone-order",
        json!({}),
    );
    let mut s = s;
    run(&mut s, "course.fix_accessibility", json!({}));
    let slide = s.course.slide("s1").expect("s1");
    assert!(slide.object("t1").expect("t1").0.phone.is_none());
    let t2_phone = slide.object("t2").expect("t2").0.phone.expect("t2 phone");
    assert_eq!(t2_phone.order, None);
    assert!(t2_phone.keep_with_next);
}

#[test]
fn fix_decorative_interactive_only_when_named_and_undoes() {
    let named = session_from(json!({
        "schema_version": 1, "id": "c", "title": "C",
        "scenes": [{ "id": "sc", "title": "S", "slides": [{
            "id": "s1", "title": "One",
            "objects": [
                { "id": "btn", "decorative": true, "kind": { "type": "button", "label": "Next" }, "frame": { "x": 10, "y": 10, "w": 120, "h": 40 } }
            ]
        }] }]
    }));
    assert_fix_removes_only_target_and_undoes_exact_bytes(
        named,
        "decorative-interactive",
        json!({}),
    );

    // Without a label or description it must NOT be cleared (would become control-name).
    let mut unnamed = session_from(json!({
        "schema_version": 1, "id": "c", "title": "C",
        "scenes": [{ "id": "sc", "title": "S", "slides": [{
            "id": "s1", "title": "One",
            "objects": [
                { "id": "btn", "decorative": true, "kind": { "type": "button", "label": "" }, "frame": { "x": 10, "y": 10, "w": 120, "h": 40 } }
            ]
        }] }]
    }));
    let steps = unnamed.undo_len();
    let out = run(&mut unnamed, "course.fix_accessibility", json!({}));
    assert_eq!(out["fixed"], 0);
    assert_eq!(unnamed.undo_len(), steps);
    assert!(
        unnamed
            .course
            .slide("s1")
            .expect("s1")
            .object("btn")
            .expect("btn")
            .0
            .decorative
    );
}

#[test]
fn fix_slide_title_from_text_question_prompt_and_languages_preserved() {
    let s = session_from(json!({
        "schema_version": 1, "id": "c", "title": "C", "language": "en",
        "languages": [{
            "tag": "fr",
            "texts": {
                "slide/s1/title": { "source": "Old", "text": "Titre FR" },
                "slide/s1/object/t1/text": { "source": "Line one\nLine two", "text": "Ligne FR" }
            }
        }],
        "scenes": [{ "id": "sc", "title": "S", "slides": [{
            "id": "s1", "title": "",
            "objects": [
                { "id": "t1", "kind": { "type": "text", "text": "  Line one\n\nLine   two  " }, "frame": { "x": 10, "y": 10, "w": 300, "h": 60 } }
            ]
        }] }]
    }));
    let mut s_check = Session::new(s.course.clone());
    assert_fix_removes_only_target_and_undoes_exact_bytes(s, "slide-title", json!({}));
    run(&mut s_check, "course.fix_accessibility", json!({}));
    assert_eq!(
        s_check.course.slide("s1").expect("s1").title,
        "Line one Line two"
    );
    let fr = &s_check.course.languages[0];
    assert_eq!(fr.texts["slide/s1/title"].text, "Titre FR");
    assert_eq!(fr.texts["slide/s1/object/t1/text"].text, "Ligne FR");

    // Question slide uses prompt when there is no title object.
    let mut q = session_from(json!({
        "schema_version": 1, "id": "c", "title": "C",
        "scenes": [{ "id": "sc", "title": "S", "slides": [{
            "id": "q1", "title": "",
            "question": {
                "kind": "true_false",
                "prompt": "Is the sky blue?",
                "choices": [
                    { "id": "t", "text": "True", "correct": true },
                    { "id": "f", "text": "False" }
                ]
            }
        }] }]
    }));
    run(&mut q, "course.fix_accessibility", json!({}));
    assert_eq!(q.course.slide("q1").expect("q1").title, "Is the sky blue?");
}

#[test]
fn fix_text_size_raises_all_runs_below_16_and_undoes() {
    let s = session_from(json!({
        "schema_version": 1, "id": "c", "title": "C",
        "scenes": [{ "id": "sc", "title": "S", "slides": [{
            "id": "s1", "title": "One",
            "objects": [{
                "id": "t1",
                "kind": {
                    "type": "text",
                    "text": "Small inherits Big",
                    "style": { "size": 12.0 },
                    "runs": [
                        { "text": "Small ", "size": 11.0 },
                        { "text": "inherits " },
                        { "text": "Big", "size": 24.0 }
                    ]
                },
                "frame": { "x": 10, "y": 10, "w": 300, "h": 60 }
            }]
        }] }]
    }));
    let mut verify = Session::new(s.course.clone());
    assert_fix_removes_only_target_and_undoes_exact_bytes(
        s,
        "text-size",
        json!({ "fixes": [{ "check": "text-size", "slide": "s1", "object": "t1" }] }),
    );
    // Safe Fix all must NOT touch one-at-a-time text-size.
    let mut safe_only = Session::new(verify.course.clone());
    assert_eq!(
        run(&mut safe_only, "course.fix_accessibility", json!({}))["fixed"],
        0
    );
    run(
        &mut verify,
        "course.fix_accessibility",
        json!({ "fixes": [{ "check": "text-size", "slide": "s1", "object": "t1" }] }),
    );
    if let ObjectKind::Text { style, runs, .. } = &verify
        .course
        .slide("s1")
        .expect("s1")
        .object("t1")
        .expect("t1")
        .0
        .kind
    {
        assert_eq!(style.size, 16.0);
        assert_eq!(runs[0].size, Some(16.0));
        assert_eq!(runs[1].size, None);
        assert_eq!(runs[2].size, Some(24.0));
    } else {
        panic!("expected text");
    }
}

#[test]
fn fix_target_size_grows_around_center_clamps_inside_slide_and_skips_locked() {
    let s = session_from(json!({
        "schema_version": 1, "id": "c", "title": "C",
        "slide_size": { "w": 720, "h": 405 },
        "scenes": [{ "id": "sc", "title": "S", "slides": [{
            "id": "s1", "title": "One",
            "objects": [
                { "id": "mid", "kind": { "type": "button", "label": "M" }, "frame": { "x": 100, "y": 100, "w": 10, "h": 12 } },
                { "id": "edge", "kind": { "type": "button", "label": "E" }, "frame": { "x": 712, "y": 2, "w": 8, "h": 10 } },
                { "id": "lock", "locked": true, "kind": { "type": "button", "label": "L" }, "frame": { "x": 50, "y": 50, "w": 10, "h": 10 } }
            ]
        }] }]
    }));
    let mut mid_s = Session::new(s.course.clone());
    let before = mid_s.course.to_json().expect("before");
    run(
        &mut mid_s,
        "course.fix_accessibility",
        json!({ "fixes": [
            { "check": "target-size", "slide": "s1", "object": "mid" },
            { "check": "target-size", "slide": "s1", "object": "edge" },
            { "check": "target-size", "slide": "s1", "object": "lock" }
        ] }),
    );
    let slide = mid_s.course.slide("s1").expect("s1");
    let mid = slide.object("mid").expect("mid").0.frame;
    assert_eq!((mid.x, mid.y, mid.w, mid.h), (93.0, 94.0, 24.0, 24.0));
    let edge = slide.object("edge").expect("edge").0.frame;
    assert_eq!((edge.x, edge.y, edge.w, edge.h), (696.0, 0.0, 24.0, 24.0));
    let lock = slide.object("lock").expect("lock").0.frame;
    assert_eq!((lock.x, lock.y, lock.w, lock.h), (50.0, 50.0, 10.0, 10.0));
    mid_s.undo().expect("undo");
    assert_eq!(mid_s.course.to_json().expect("after"), before);
}

#[test]
fn fix_autoplay_control_and_phone_hidden_findings() {
    let audio_s = session_from(json!({
        "schema_version": 1, "id": "c", "title": "C",
        "scenes": [{ "id": "sc", "title": "S", "slides": [{
            "id": "s1", "title": "One",
            "objects": [{
                "id": "a1",
                "kind": { "type": "audio", "src": "clip.mp3", "autoplay": true, "captions": "clip.vtt" },
                "frame": { "x": 10, "y": 10, "w": 120, "h": 40 }
            }]
        }] }]
    }));
    assert_fix_removes_only_target_and_undoes_exact_bytes(
        audio_s,
        "autoplay-control",
        json!({ "fixes": [{ "check": "autoplay-control", "slide": "s1", "object": "a1" }] }),
    );

    let way_on = session_from(json!({
        "schema_version": 1, "id": "c", "title": "C",
        "player": { "phone_layout": "column", "show_nav": false, "show_menu": false },
        "scenes": [{ "id": "sc", "title": "S", "slides": [
            {
                "id": "s1", "title": "One",
                "objects": [
                    { "id": "intro", "kind": { "type": "text", "text": "Intro" }, "frame": { "x": 10, "y": 10, "w": 200, "h": 40 } },
                    {
                        "id": "go",
                        "phone": { "hide": true },
                        "kind": { "type": "button", "label": "Next" },
                        "frame": { "x": 10, "y": 80, "w": 120, "h": 40 }
                    }
                ],
                "triggers": [{
                    "when": { "event": "click", "object": "go" },
                    "action": { "action": "jump_to_slide", "target": { "id": "s2" } }
                }]
            },
            { "id": "s2", "title": "Two" }
        ] }]
    }));
    assert_fix_removes_only_target_and_undoes_exact_bytes(
        way_on,
        "phone-hidden-way-on",
        json!({ "fixes": [{ "check": "phone-hidden-way-on", "slide": "s1", "object": "go" }] }),
    );

    let vid_hidden = session_from(json!({
        "schema_version": 1, "id": "c", "title": "C",
        "player": { "phone_layout": "column", "next_requires": { "kind": "videos_watched" } },
        "scenes": [{ "id": "sc", "title": "S", "slides": [{
            "id": "s1", "title": "One",
            "objects": [
                { "id": "intro", "kind": { "type": "text", "text": "Watch" }, "frame": { "x": 10, "y": 10, "w": 200, "h": 40 } },
                {
                    "id": "v1",
                    "description": "Demo video",
                    "phone": { "hide": true },
                    "kind": { "type": "video", "src": "v.mp4", "captions": "v.vtt" },
                    "frame": { "x": 10, "y": 80, "w": 320, "h": 180 }
                }
            ]
        }] }]
    }));
    assert_fix_removes_only_target_and_undoes_exact_bytes(
        vid_hidden,
        "phone-hidden-video",
        json!({ "fixes": [{ "check": "phone-hidden-video", "slide": "s1", "object": "v1" }] }),
    );
}

#[test]
fn fix_all_covers_master_bank_slide_and_layer_in_one_undo_step() {
    let mut s = session_from(json!({
        "schema_version": 1, "id": "c", "title": "C",
        "masters": [{
            "id": "m1", "title": "",
            "objects": [{ "id": "mt", "kind": { "type": "text", "text": "Header" }, "frame": { "x": 0, "y": 0, "w": 200, "h": 40 } }]
        }],
        "banks": [{
            "id": "bk", "title": "Bank",
            "slides": [{
                "id": "bs1", "title": "",
                "question": {
                    "kind": "true_false", "prompt": "Bank question?",
                    "choices": [
                        { "id": "t", "text": "True", "correct": true },
                        { "id": "f", "text": "False" }
                    ]
                }
            }]
        }],
        "scenes": [{ "id": "sc", "title": "S", "slides": [{
            "id": "s1", "title": "Main",
            "objects": [{ "id": "b1", "kind": { "type": "button", "label": "A" }, "frame": { "x": 10, "y": 10, "w": 120, "h": 40 }, "focus_order": 1 }],
            "layers": [{
                "id": "l1", "name": "L1", "duration_ms": 5000,
                "objects": [{ "id": "lb", "kind": { "type": "button", "label": "B" }, "frame": { "x": 10, "y": 60, "w": 120, "h": 40 }, "focus_order": 1 }]
            }]
        }] }]
    }));
    let before = s.course.to_json().expect("before");
    let steps = s.undo_len();
    let out = run(&mut s, "course.fix_accessibility", json!({}));
    assert_eq!(out["fixed"], 3);
    assert_eq!(s.undo_len(), steps + 1);
    assert_eq!(s.course.master("m1").expect("m1").title, "Header");
    assert_eq!(
        s.course.bank_slide("bs1").expect("bs1").title,
        "Bank question?"
    );
    let slide: &Slide = s.course.slide("s1").expect("s1");
    assert_ne!(
        slide.object("b1").expect("b1").0.focus_order,
        slide.object("lb").expect("lb").0.focus_order
    );
    s.undo().expect("undo");
    assert_eq!(s.course.to_json().expect("after"), before);
}

#[test]
fn bad_and_empty_params_are_handled_cleanly() {
    let mut s = session_from(json!({
        "schema_version": 1, "id": "c", "title": "C",
        "scenes": [{ "id": "sc", "title": "S", "slides": [{ "id": "s1", "title": "One" }] }]
    }));
    assert!(
        s.execute(
            "course.fix_accessibility",
            &json!({ "fixes": [{ "check": "slide-title", "extra": 1 }] })
        )
        .is_err()
    );
    assert!(
        s.execute(
            "course.fix_accessibility",
            &json!({ "fixes": "not-an-array" })
        )
        .is_err()
    );
    let steps = s.undo_len();
    let out = run(&mut s, "course.fix_accessibility", json!({}));
    assert_eq!(out["fixed"], 0);
    assert_eq!(s.undo_len(), steps);

    let out = run(&mut s, "course.fix_accessibility", json!({ "fixes": [] }));
    assert_eq!(out["fixed"], 0);
    assert_eq!(s.undo_len(), steps);

    let out = run(
        &mut s,
        "course.fix_accessibility",
        json!({ "fixes": [
            { "check": "nonexistent", "slide": "s1" },
            { "check": "slide-title", "slide": "missing" },
            { "check": "alt-text", "slide": "s1" }
        ] }),
    );
    assert_eq!(out["fixed"], 0);
    assert_eq!(out["skipped"].as_array().map(Vec::len), Some(3));
    assert_eq!(s.undo_len(), steps);
}

#[test]
fn phone_hidden_video_on_master_is_fixed_and_undoes() {
    let s = session_from(json!({
        "schema_version": 1, "id": "c", "title": "C",
        "player": { "phone_layout": "column", "next_requires": { "kind": "videos_watched" } },
        "masters": [{
            "id": "m1", "title": "Master",
            "objects": [{
                "id": "mv1",
                "description": "Master clip",
                "phone": { "hide": true },
                "kind": { "type": "video", "src": "v.mp4", "captions": "v.vtt" },
                "frame": { "x": 10, "y": 80, "w": 320, "h": 180 }
            }],
            "triggers": [{
                "when": { "event": "timeline_starts" },
                "action": { "action": "pause_media", "object": "mv1" }
            }]
        }],
        "scenes": [{ "id": "sc", "title": "S", "slides": [{
            "id": "s1", "title": "One", "master": "m1",
            "objects": [
                { "id": "intro", "kind": { "type": "text", "text": "Watch" }, "frame": { "x": 10, "y": 10, "w": 200, "h": 40 } }
            ]
        }] }]
    }));
    assert_fix_removes_only_target_and_undoes_exact_bytes(
        s,
        "phone-hidden-video",
        json!({ "fixes": [{ "check": "phone-hidden-video", "slide": "s1", "object": "mv1" }] }),
    );
}

#[test]
fn phone_hidden_way_on_for_hidden_group_is_fixed_and_undoes() {
    let s = session_from(json!({
        "schema_version": 1, "id": "c", "title": "C",
        "player": { "phone_layout": "column", "show_nav": false, "show_menu": false },
        "scenes": [{ "id": "sc", "title": "S", "slides": [
            {
                "id": "s1", "title": "One",
                "objects": [
                    { "id": "intro", "kind": { "type": "text", "text": "Intro" }, "frame": { "x": 10, "y": 10, "w": 200, "h": 40 } },
                    { "id": "g_bg", "group": "g1", "phone": { "hide": true }, "kind": { "type": "shape", "shape": "rectangle", "fill": "#2F6FEB" }, "frame": { "x": 10, "y": 80, "w": 120, "h": 44 } },
                    { "id": "g_lbl", "group": "g1", "phone": { "hide": true }, "kind": { "type": "text", "text": "Continue", "style": { "color": "#FFFFFF", "size": 18.0 } }, "frame": { "x": 20, "y": 88, "w": 100, "h": 28 } }
                ],
                "groups": [{ "id": "g1", "name": "Continue", "interactive": true }],
                "triggers": [{
                    "when": { "event": "click", "object": "g1" },
                    "action": { "action": "jump_to_slide", "target": { "id": "s2" } }
                }]
            },
            { "id": "s2", "title": "Two" }
        ] }]
    }));
    assert_fix_removes_only_target_and_undoes_exact_bytes(
        s,
        "phone-hidden-way-on",
        json!({ "fixes": [{ "check": "phone-hidden-way-on", "slide": "s1", "object": "g1" }] }),
    );
}

#[test]
fn targeted_fix_skips_objects_without_finding_and_respects_phone_order_object() {
    let mut s = session_from(json!({
        "schema_version": 1, "id": "c", "title": "C",
        "player": { "phone_layout": "column" },
        "scenes": [{ "id": "sc", "title": "S", "slides": [{
            "id": "s1", "title": "One",
            "objects": [
                { "id": "decor_text", "decorative": true, "kind": { "type": "text", "text": "Ornament", "style": { "size": 10.0 } }, "frame": { "x": 10, "y": 10, "w": 100, "h": 30 } },
                { "id": "divider", "kind": { "type": "shape", "shape": "rectangle", "fill": "#CCCCCC" }, "frame": { "x": 10, "y": 50, "w": 200, "h": 2 } },
                { "id": "paused_audio", "kind": { "type": "audio", "src": "a.mp3", "autoplay": true, "captions": "a.vtt" }, "frame": { "x": 10, "y": 70, "w": 100, "h": 40 } },
                { "id": "pause_btn", "kind": { "type": "button", "label": "Pause" }, "frame": { "x": 120, "y": 70, "w": 100, "h": 40 }, "phone": { "hide": true } },
                { "id": "hidden_audio", "initial_state": "hidden", "kind": { "type": "audio", "src": "b.mp3", "autoplay": true, "captions": "b.vtt" }, "frame": { "x": 10, "y": 120, "w": 100, "h": 40 } },
                { "id": "p1", "kind": { "type": "text", "text": "One" }, "frame": { "x": 10, "y": 170, "w": 100, "h": 40 }, "phone": { "order": 1200 } },
                { "id": "p2", "kind": { "type": "text", "text": "Two" }, "frame": { "x": 120, "y": 170, "w": 100, "h": 40 }, "phone": { "order": 0 } }
            ],
            "triggers": [{
                "when": { "event": "click", "object": "pause_btn" },
                "action": { "action": "pause_media", "object": "paused_audio" }
            }]
        }] }]
    }));
    let steps = s.undo_len();
    let out = run(
        &mut s,
        "course.fix_accessibility",
        json!({ "fixes": [
            { "check": "decorative-interactive", "slide": "s1", "object": "decor_text" },
            { "check": "text-size", "slide": "s1", "object": "decor_text" },
            { "check": "target-size", "slide": "s1", "object": "divider" },
            { "check": "autoplay-control", "slide": "s1", "object": "paused_audio" },
            { "check": "autoplay-control", "slide": "s1", "object": "hidden_audio" },
            { "check": "phone-hidden-video", "slide": "s1", "object": "pause_btn" },
            { "check": "phone-order", "slide": "s1", "object": "missing_obj" }
        ] }),
    );
    assert_eq!(
        out["fixed"], 0,
        "none of these had the requested finding: {out}"
    );
    assert_eq!(out["skipped"].as_array().map(Vec::len), Some(7));
    assert_eq!(s.undo_len(), steps);

    // Targeting one specific object for phone-order only clears that object.
    let out = run(
        &mut s,
        "course.fix_accessibility",
        json!({ "fixes": [{ "check": "phone-order", "slide": "s1", "object": "p1" }] }),
    );
    assert_eq!(out["fixed"], 1);
    let slide = s.course.slide("s1").expect("s1");
    assert!(slide.object("p1").expect("p1").0.phone.is_none());
    assert_eq!(
        slide
            .object("p2")
            .expect("p2")
            .0
            .phone
            .and_then(|p| p.order),
        Some(0),
        "p2 should not be modified when only p1 was requested"
    );
}

#[test]
fn slide_title_prefers_visible_non_decorative_text_over_hidden_or_decorative() {
    let mut s = session_from(json!({
        "schema_version": 1, "id": "c", "title": "C",
        "scenes": [{ "id": "sc", "title": "S", "slides": [{
            "id": "s1", "title": "",
            "objects": [
                { "id": "popup", "initial_state": "hidden", "kind": { "type": "text", "text": "Try again!" }, "frame": { "x": 10, "y": 10, "w": 200, "h": 40 } },
                { "id": "badge", "decorative": true, "kind": { "type": "text", "text": "01" }, "frame": { "x": 10, "y": 60, "w": 60, "h": 40 } },
                { "id": "heading", "kind": { "type": "text", "text": "Safety rules" }, "frame": { "x": 10, "y": 110, "w": 300, "h": 40 } }
            ]
        }] }]
    }));
    run(&mut s, "course.fix_accessibility", json!({}));
    assert_eq!(s.course.slide("s1").expect("s1").title, "Safety rules");
}

#[test]
fn accept_finding_command_undo_fix_all_report_and_duplicate() {
    let mut s = session_from(json!({
        "schema_version": 1, "id": "c", "title": "Course",
        "scenes": [{ "id": "sc", "title": "S", "slides": [{
            "id": "s1", "title": "",
            "objects": [
                { "id": "img1", "kind": { "type": "image", "src": "a.png", "alt": "" }, "frame": { "x": 10, "y": 10, "w": 100, "h": 100 } },
                { "id": "b1", "decorative": true, "kind": { "type": "button", "label": "Next" }, "frame": { "x": 10, "y": 130, "w": 120, "h": 40 } }
            ]
        }] }]
    }));

    // Wrong / extreme params rejected cleanly.
    assert!(
        s.execute(
            "course.accept_finding",
            &json!({ "check": "", "accept": true })
        )
        .is_err()
    );
    assert!(
        s.execute(
            "course.accept_finding",
            &json!({ "check": "bad\ncheck", "accept": true })
        )
        .is_err()
    );
    assert!(
        s.execute(
            "course.accept_finding",
            &json!({ "check": "alt-text", "slide": "s1", "object": "missing", "accept": true })
        )
        .is_err()
    );

    // Accepting an error-severity finding works (alt-text on img1) in one undo step.
    let undo_before = s.undo_len();
    let res = run(
        &mut s,
        "course.accept_finding",
        json!({ "check": "alt-text", "slide": "s1", "object": "img1", "accept": true }),
    );
    assert_eq!(res["changed"], 1);
    assert_eq!(s.undo_len(), undo_before + 1);

    // Idempotent second accept creates no extra undo step.
    let again = run(
        &mut s,
        "course.accept_finding",
        json!({ "check": "alt-text", "slide": "s1", "object": "img1", "accept": true }),
    );
    assert_eq!(again["changed"], 0);
    assert_eq!(s.undo_len(), undo_before + 1);

    // course.audit moves it into `accepted`, never silently dropped.
    let audit = run(&mut s, "course.audit", json!({}));
    assert!(
        !audit["findings"]
            .as_array()
            .expect("findings")
            .iter()
            .any(|f| f["check"] == "alt-text")
    );
    assert_eq!(audit["accepted"].as_array().expect("accepted").len(), 1);

    // Undo and redo restore accepted_checks in one step.
    s.undo().expect("undo");
    assert!(s.course.accepted_checks.is_empty());
    s.redo().expect("redo");
    assert_eq!(s.course.accepted_checks.len(), 1);

    // Accepting slide-title keeps Fix all from changing slide title.
    run(
        &mut s,
        "course.accept_finding",
        json!({ "check": "slide-title", "slide": "s1", "accept": true }),
    );
    let report = crate::course_report::course_report(
        &s.course,
        crate::pretend_lms::LmsTestStandard::Scorm12,
        None,
    );
    assert_eq!(report.accepted.len(), 2);
    assert!(
        !report
            .findings
            .iter()
            .any(|f| f.check == "alt-text" || f.check == "slide-title")
    );
    let md = report.to_markdown(crate::course_report::ReportView::ByIssue);
    assert!(
        md.contains("Accepted: 2 findings left out of the counts above"),
        "{md}"
    );
    assert!(md.contains("## Accepted (2)"), "{md}");

    let fix_res = run(&mut s, "course.fix_accessibility", json!({}));
    assert_eq!(fix_res["fixed"], 1);
    assert_eq!(s.course.slide("s1").expect("s1").title, "");
    assert!(
        !s.course
            .slide("s1")
            .expect("s1")
            .object("b1")
            .expect("b1")
            .0
            .decorative
    );

    // Duplicating a slide does NOT carry acceptances over.
    let dup = run(&mut s, "slide.duplicate", json!({ "slide": "s1" }));
    let new_id = dup["id"].as_str().expect("new slide id").to_owned();
    assert!(
        !s.course
            .accepted_checks
            .iter()
            .any(|a| a.slide.as_deref() == Some(new_id.as_str()))
    );
    let after_dup = s.course.audit();
    assert!(
        after_dup
            .findings
            .iter()
            .any(|f| f.check == "alt-text" && f.slide.as_deref() == Some(new_id.as_str()))
    );
}

#[test]
fn fix_slide_title_skips_hidden_popup_and_decorative_text() {
    let mut s = session_from(json!({
        "schema_version": 1, "id": "c", "title": "C",
        "scenes": [{ "id": "sc", "title": "S", "slides": [{
            "id": "s1", "title": "",
            "objects": [
                {
                    "id": "popup",
                    "initial_state": "hidden",
                    "kind": { "type": "text", "text": "Wrong answer! Try again." },
                    "frame": { "x": 10, "y": 10, "w": 300, "h": 60 }
                },
                {
                    "id": "watermark",
                    "decorative": true,
                    "kind": { "type": "text", "text": "DRAFT" },
                    "frame": { "x": 10, "y": 80, "w": 200, "h": 40 }
                }
            ]
        }] }]
    }));
    let out = run(&mut s, "course.fix_accessibility", json!({}));
    assert_eq!(out["fixed"], 0);
    assert_eq!(s.course.slide("s1").expect("s1").title, "");
    let finding = s
        .course
        .audit()
        .findings
        .into_iter()
        .find(|f| f.check == "slide-title")
        .expect("slide-title finding");
    assert!(matches!(
        coursecraft_course::suggest_audit_fix(&s.course, &finding),
        Some(coursecraft_course::AuditFix::GoTo(
            coursecraft_course::AuditTarget::SlideTitle { .. }
        ))
    ));
}

#[test]
fn stale_accepted_entries_do_not_block_accepting_new_findings() {
    let mut s = session_from(json!({
        "schema_version": 1, "id": "c", "title": "C",
        "scenes": [{ "id": "sc", "title": "S", "slides": [{
            "id": "s1", "title": "One",
            "objects": [{
                "id": "img1",
                "kind": { "type": "image", "src": "a.png", "alt": "" },
                "frame": { "x": 10, "y": 10, "w": 100, "h": 100 }
            }]
        }] }]
    }));
    for i in 0..coursecraft_course::MAX_ACCEPTED_CHECKS {
        s.course
            .accepted_checks
            .push(coursecraft_course::AcceptedCheck {
                check: "alt-text".to_owned(),
                slide: Some("gone".to_owned()),
                object: Some(format!("o{i}")),
                objects: Vec::new(),
                fingerprint: "0123456789abcdef0123456789abcdef".to_owned(),
            });
    }
    let out = run(
        &mut s,
        "course.accept_finding",
        json!({ "check": "alt-text", "slide": "s1", "object": "img1", "accept": true }),
    );
    assert_eq!(out["changed"], 1);
    assert_eq!(out["accepted"], 1);
    assert_eq!(s.course.accepted_checks.len(), 1);
    s.undo().expect("undo");
    assert_eq!(
        s.course.accepted_checks.len(),
        coursecraft_course::MAX_ACCEPTED_CHECKS
    );
}
