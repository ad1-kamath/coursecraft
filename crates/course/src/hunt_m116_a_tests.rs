//! Break-it hunt M116 Area A: accessibility fixes, "This is fine", player labels.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::{
    Course, MAX_ACCEPTED_CHECKS, accepted_check_for, parse_accepted_checks, player_label_language,
    prune_accepted_checks, serialize_accepted_checks,
};
use serde_json::json;

fn course(value: serde_json::Value) -> Course {
    Course::from_json(&value.to_string()).expect("course json")
}

#[test]
fn hunt_m116_a_private_use_and_extension_subtags_do_not_change_the_label_script() {
    assert_eq!(
        player_label_language(Some("fr-CA-x-test")),
        "fr",
        "a private-use subtag is not a script subtag"
    );
    assert_eq!(
        player_label_language(Some("ar-x-Latn")),
        "ar",
        "x-Latn is private use, not an explicit Latin script"
    );
    assert_eq!(
        player_label_language(Some("zh-TW-x-Hans")),
        "zh-Hant",
        "Taiwan stays Traditional Chinese whatever a private-use subtag says"
    );
}

#[test]
fn hunt_m116_a_macau_chinese_is_named_in_traditional_chinese() {
    let name = crate::language_own_name("zh-MO").expect("Chinese (Macao) has a name");
    assert!(
        name.contains("繁"),
        "zh-MO is written in Traditional Chinese, not {name:?}"
    );
}

#[test]
fn hunt_m116_a_accepted_check_stops_being_accepted_once_the_problem_is_fixed() {
    let mut c = course(json!({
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
    let finding = c
        .audit()
        .findings
        .into_iter()
        .find(|f| f.check == "alt-text" && f.object.as_deref() == Some("img1"))
        .expect("alt-text finding");
    c.accepted_checks.push(accepted_check_for(&c, &finding));
    assert_eq!(c.audit().accepted.len(), 1);

    // The author writes alt text: the finding is fixed. Saving must forget the
    // acceptance instead of keeping it for the same empty-alt state later.
    if let crate::ObjectKind::Image { alt, .. } = &mut c.scenes[0].slides[0].objects[0].kind {
        *alt = "Company logo".to_owned();
    }
    assert!(c.audit().findings.is_empty() && c.audit().accepted.is_empty());
    let bytes = serialize_accepted_checks(&c);
    let saved = bytes
        .as_deref()
        .map(parse_accepted_checks)
        .unwrap_or_default();
    assert!(
        saved.is_empty(),
        "a fixed finding must not leave its acceptance in checks.json"
    );

    if let crate::ObjectKind::Image { alt, .. } = &mut c.scenes[0].slides[0].objects[0].kind {
        alt.clear();
    }
    c.accepted_checks = saved;
    let report = c.audit();
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.check == "alt-text" && f.object.as_deref() == Some("img1")),
        "deleting the alt text again must be a new finding, not the old accepted one"
    );
}

#[test]
fn hunt_m116_a_fix_all_clears_safe_focus_order_it_unlocks_in_the_same_pass() {
    let mut c = course(json!({
        "schema_version": 1, "id": "c", "title": "C",
        "scenes": [{ "id": "sc", "title": "S", "slides": [{
            "id": "s1", "title": "One",
            "objects": [
                {
                    "id": "b1",
                    "decorative": true,
                    "kind": { "type": "button", "label": "Next" },
                    "frame": { "x": 10, "y": 10, "w": 120, "h": 40 },
                    "focus_order": 1
                },
                {
                    "id": "b2",
                    "kind": { "type": "button", "label": "Back" },
                    "frame": { "x": 10, "y": 60, "w": 120, "h": 40 },
                    "focus_order": 1
                }
            ]
        }] }]
    }));
    let outcome = crate::fix_accessibility(&mut c, None);
    let report = c.audit();
    assert!(
        !report.findings.iter().any(|f| f.check == "focus-order"),
        "Fix all left a safe focus-order finding it unlocked: findings={:?}, fixed={}",
        report.findings,
        outcome.fixed
    );
    assert!(
        !report
            .findings
            .iter()
            .any(|f| f.check == "decorative-interactive")
    );
    assert_eq!(outcome.fixed, 2);
}

#[test]
fn hunt_m116_a_accepted_master_video_survives_saving_checks() {
    let mut c = course(json!({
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
    let finding = c
        .audit()
        .findings
        .into_iter()
        .find(|f| f.check == "phone-hidden-video" && f.object.as_deref() == Some("mv1"))
        .expect("master video finding");
    c.accepted_checks.push(accepted_check_for(&c, &finding));
    assert_eq!(c.audit().accepted.len(), 1);

    // The entry refers to a live video on the slide's master; it must not be
    // pruned as though the id had to be on the slide itself.
    assert_eq!(prune_accepted_checks(&c).len(), 1);
    let bytes = serialize_accepted_checks(&c).expect("live accepted check must serialize");
    assert_eq!(parse_accepted_checks(&bytes).len(), 1);
}

#[test]
fn hunt_m116_a_accepted_master_video_comes_back_when_video_changes() {
    let mut c = course(json!({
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
    let finding = c
        .audit()
        .findings
        .into_iter()
        .find(|f| f.check == "phone-hidden-video" && f.object.as_deref() == Some("mv1"))
        .expect("master video finding");
    c.accepted_checks.push(accepted_check_for(&c, &finding));
    assert_eq!(c.audit().accepted.len(), 1);

    if let crate::ObjectKind::Video { src, .. } = &mut c.masters[0].objects[0].kind {
        *src = "different.mp4".to_owned();
    }
    let report = c.audit();
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.check == "phone-hidden-video" && f.object.as_deref() == Some("mv1")),
        "changing the master video must bring the accepted finding back: accepted={:?}",
        report.accepted
    );
}

#[test]
fn hunt_m116_a_accepted_hidden_group_finding_survives_saving_checks() {
    let mut c = course(json!({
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
    let finding = c
        .audit()
        .findings
        .into_iter()
        .find(|f| f.check == "phone-hidden-way-on" && f.object.as_deref() == Some("g1"))
        .expect("group finding");
    c.accepted_checks.push(accepted_check_for(&c, &finding));
    assert_eq!(c.audit().accepted.len(), 1);

    assert_eq!(prune_accepted_checks(&c).len(), 1);
    let bytes = serialize_accepted_checks(&c).expect("live accepted group check must serialize");
    assert_eq!(parse_accepted_checks(&bytes).len(), 1);
}

#[test]
fn hunt_m116_a_accepted_unknown_contrast_over_picture_comes_back_on_new_picture() {
    let mut c = course(json!({
        "schema_version": 1, "id": "c", "title": "C",
        "scenes": [{ "id": "sc", "title": "S", "slides": [{
            "id": "s1", "title": "One",
            "objects": [
                {
                    "id": "bg",
                    "kind": { "type": "image", "src": "a.png", "alt": "Background" },
                    "frame": { "x": 0, "y": 0, "w": 1280, "h": 720 }
                },
                {
                    "id": "t1",
                    "kind": { "type": "text", "text": "Hello", "style": { "size": 20.0, "color": "#333333" } },
                    "frame": { "x": 40, "y": 40, "w": 300, "h": 60 }
                }
            ]
        }] }]
    }));
    let finding = c
        .audit()
        .findings
        .into_iter()
        .find(|f| f.check == "contrast-unknown" && f.object.as_deref() == Some("t1"))
        .expect("contrast-unknown over picture");
    c.accepted_checks.push(accepted_check_for(&c, &finding));
    assert_eq!(c.audit().accepted.len(), 1);

    if let crate::ObjectKind::Image { src, .. } = &mut c.scenes[0].slides[0].objects[0].kind {
        *src = "b.png".to_owned();
    }
    let report = c.audit();
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.check == "contrast-unknown" && f.object.as_deref() == Some("t1")),
        "replacing the picture under the text must bring the finding back"
    );
}

#[test]
fn hunt_m116_a_many_live_accepted_checks_still_serialize() {
    let mut slides = Vec::with_capacity(600);
    for si in 0..600usize {
        let slide_id = format!("s_{:0>210}_{si:04}", "");
        assert!(slide_id.len() <= crate::MAX_CHECK_REF_BYTES);
        let mut objects = Vec::with_capacity(15);
        for oi in 0..15usize {
            let obj_id = format!("o_{:0>210}_{oi:04}", "");
            assert!(obj_id.len() <= crate::MAX_CHECK_REF_BYTES);
            objects.push(json!({
                "id": obj_id,
                "kind": { "type": "image", "src": "a.png", "alt": "" },
                "frame": { "x": 10, "y": 10, "w": 40, "h": 40 }
            }));
        }
        slides.push(json!({
            "id": slide_id,
            "title": "One",
            "objects": objects
        }));
    }
    let mut c = course(json!({
        "schema_version": 1, "id": "c", "title": "C",
        "scenes": [{ "id": "sc", "title": "S", "slides": slides }]
    }));
    let findings = c.audit().findings;
    let count = findings.len();
    assert_eq!(count, 9_000);
    assert!(count < MAX_ACCEPTED_CHECKS);
    for finding in &findings {
        c.accepted_checks.push(accepted_check_for(&c, finding));
    }
    assert_eq!(prune_accepted_checks(&c).len(), count);
    let bytes = serialize_accepted_checks(&c).expect(
        "a live accepted-checks list under MAX_ACCEPTED_CHECKS must not silently serialize to nothing",
    );
    assert!(bytes.len() <= crate::MAX_CHECKS_BYTES);
    let parsed = parse_accepted_checks(&bytes);
    assert!(parsed.len() > 5_000, "got only {} entries", parsed.len());
}

#[test]
fn hunt_m116_a_two_identical_small_text_runs_can_be_accepted_separately() {
    let mut c = course(json!({
        "schema_version": 1, "id": "c", "title": "C",
        "scenes": [{ "id": "sc", "title": "S", "slides": [{
            "id": "s1", "title": "One",
            "objects": [{
                "id": "t1",
                "kind": {
                    "type": "text",
                    "text": "SameSame",
                    "style": { "font": "Inter", "size": 11.0, "color": "#111111" },
                    "runs": [
                        { "text": "Same", "size": 11.0 },
                        { "text": "Same", "size": 11.0 }
                    ]
                },
                "frame": { "x": 10, "y": 10, "w": 300, "h": 60 }
            }]
        }] }]
    }));
    let findings: Vec<_> = c
        .audit()
        .findings
        .into_iter()
        .filter(|f| f.check == "text-size" && f.object.as_deref() == Some("t1"))
        .collect();
    assert_eq!(findings.len(), 2);
    let first = accepted_check_for(&c, &findings[0]);
    let second = accepted_check_for(&c, &findings[1]);
    assert_ne!(
        first, second,
        "two findings on two runs must not share one accepted-check key"
    );
    c.accepted_checks.push(first);
    assert_eq!(
        c.audit()
            .findings
            .iter()
            .filter(|f| f.check == "text-size" && f.object.as_deref() == Some("t1"))
            .count(),
        1
    );
}
