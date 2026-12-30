//! Prove that `focus-order` repair keeps the exact Tab order a learner gets today,
//! across ties, interactive groups, layers, links, untagged objects and extreme values.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use coursecraft_course::{Course, fix_accessibility};
use coursecraft_logic::{Input, Player};
use serde_json::json;

use crate::drawer::DrawerView;
use crate::focus::{ChromeVisibility, build_list_with_visibility, focus_order_candidates};

fn button(id: &str, label: &str, focus_order: Option<u32>, y: f32) -> serde_json::Value {
    let mut v = json!({
        "id": id,
        "kind": { "type": "button", "label": label },
        "frame": { "x": 40, "y": y, "w": 160, "h": 44 },
    });
    if let Some(order) = focus_order {
        v["focus_order"] = json!(order);
    }
    v
}

fn link_text(id: &str, text: &str, focus_order: Option<u32>, y: f32) -> serde_json::Value {
    let mut v = json!({
        "id": id,
        "kind": {
            "type": "text",
            "text": text,
            "runs": [{ "text": text, "link": { "type": "url", "url": "https://example.org" } }],
        },
        "frame": { "x": 40, "y": y, "w": 200, "h": 40 },
    });
    if let Some(order) = focus_order {
        v["focus_order"] = json!(order);
    }
    v
}

fn learner_list(course: &Course, show_buttons: &[&str]) -> Vec<crate::focus::FocusTarget> {
    let mut player = Player::new(course).expect("valid player");
    for button_id in show_buttons {
        let _ = player.handle(&Input::Click {
            object: (*button_id).to_owned(),
        });
    }
    build_list_with_visibility(
        &player,
        true,
        false,
        false,
        ChromeVisibility::default(),
        &DrawerView::default(),
    )
}

#[test]
fn focus_order_fix_preserves_learner_list_with_ties_groups_links_and_layers() {
    let mut course = Course::from_json(
        &json!({
            "schema_version": 1,
            "id": "c",
            "title": "Focus",
            "scenes": [{
                "id": "sc",
                "title": "S",
                "slides": [{
                    "id": "s1",
                    "title": "Slide One",
                    "objects": [
                        link_text("lnk", "Docs", Some(1), 10.0),
                        button("b1", "One", Some(1), 60.0),
                        {
                            "id": "g_shape",
                            "group": "g1",
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#2F6FEB" },
                            "frame": { "x": 40, "y": 120, "w": 120, "h": 40 }
                        },
                        button("b2", "Two", Some(1), 180.0),
                        button("b3", "Three", Some(2), 240.0),
                        button("untagged", "Last", None, 300.0)
                    ],
                    "groups": [{
                        "id": "g1",
                        "name": "Card",
                        "interactive": true,
                        "focus_order": 1
                    }],
                    "triggers": [
                        {
                            "when": { "event": "click", "object": "g1" },
                            "action": { "action": "show_layer", "layer": "l1", "others": "keep" }
                        },
                        {
                            "when": { "event": "click", "object": "b2" },
                            "action": { "action": "show_layer", "layer": "l2", "others": "keep" }
                        }
                    ],
                    "layers": [
                        {
                            "id": "l1",
                            "name": "Layer 1",
                            "duration_ms": 5000,
                            "hide_other_layers": false,
                            "objects": [
                                button("l1_a", "L1 A", Some(1), 40.0),
                                button("l1_b", "L1 B", Some(2), 100.0),
                                button("l1_u", "L1 Untag", None, 160.0)
                            ]
                        },
                        {
                            "id": "l2",
                            "name": "Layer 2",
                            "duration_ms": 5000,
                            "hide_other_layers": false,
                            "objects": [
                                button("l2_a", "L2 A", Some(1), 40.0),
                                button("l2_u", "L2 Untag", None, 100.0)
                            ]
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("course");

    let slide_before = course.slide("s1").unwrap().clone();
    let cand_before = focus_order_candidates(&slide_before);
    let base_before = learner_list(&course, &[]);
    let l1_before = learner_list(&course, &["g1"]);
    let l2_before = learner_list(&course, &["b2"]);
    let both_before = learner_list(&course, &["g1", "b2"]);

    assert!(
        course
            .audit()
            .findings
            .iter()
            .any(|f| f.check == "focus-order")
    );

    let outcome = fix_accessibility(&mut course, None);
    assert_eq!(outcome.fixed, 1);
    assert!(
        !course
            .audit()
            .findings
            .iter()
            .any(|f| f.check == "focus-order"),
        "focus-order finding should be gone: {:?}",
        course.audit().findings
    );

    let slide_after = course.slide("s1").unwrap();
    let cand_after = focus_order_candidates(slide_after);
    fn ids(list: &[crate::focus::FocusCandidate]) -> Vec<&str> {
        list.iter().map(|c| c.id.as_str()).collect()
    }
    assert_eq!(ids(&cand_after), ids(&cand_before));
    assert_eq!(learner_list(&course, &[]), base_before);
    assert_eq!(learner_list(&course, &["g1"]), l1_before);
    assert_eq!(learner_list(&course, &["b2"]), l2_before);
    assert_eq!(learner_list(&course, &["g1", "b2"]), both_before);
}

#[test]
fn focus_order_fix_handles_zero_and_u32_max_ties() {
    let mut course = Course::from_json(
        &json!({
            "schema_version": 1,
            "id": "c",
            "title": "Extremes",
            "scenes": [{
                "id": "sc",
                "title": "S",
                "slides": [{
                    "id": "s1",
                    "title": "Slide One",
                    "objects": [
                        button("z1", "Z1", Some(0), 10.0),
                        button("z2", "Z2", Some(0), 60.0),
                        button("m1", "M1", Some(u32::MAX), 120.0),
                        button("m2", "M2", Some(u32::MAX), 180.0),
                        button("u1", "U1", None, 240.0)
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("course");

    let before = learner_list(&course, &[]);
    let outcome = fix_accessibility(&mut course, None);
    assert_eq!(outcome.fixed, 1);
    assert_eq!(learner_list(&course, &[]), before);
    assert!(
        !course
            .audit()
            .findings
            .iter()
            .any(|f| f.check == "focus-order")
    );
}
