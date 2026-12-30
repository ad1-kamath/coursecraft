//! UI harness tests for Check course › Accessibility Fix and Fix all buttons.

#![allow(clippy::unwrap_used)]

use coursecraft_course::{Course, ObjectKind};
use serde_json::json;

use crate::test_harness::TestHarness;

fn open_accessibility(course: Course) -> TestHarness {
    let mut h = TestHarness::new(course);
    h.editor.ui.show_validation_window = true;
    h.editor.ui.check_tab = crate::status::CheckTab::Accessibility;
    h.editor.refresh_audit_now();
    h.idle_frame();
    h.idle_frame();
    h
}

#[test]
fn fix_all_button_runs_safe_fixes_and_sets_status_message() {
    let course = Course::from_json(
        &json!({
            "schema_version": 1, "id": "c", "title": "Course",
            "scenes": [{ "id": "sc", "title": "S", "slides": [{
                "id": "s1", "title": "",
                "objects": [
                    { "id": "t1", "kind": { "type": "text", "text": "Welcome", "style": { "size": 12.0 } }, "frame": { "x": 10, "y": 10, "w": 200, "h": 40 } },
                    { "id": "b1", "decorative": true, "kind": { "type": "button", "label": "Start" }, "frame": { "x": 10, "y": 60, "w": 120, "h": 40 }, "focus_order": 1 },
                    { "id": "b2", "kind": { "type": "button", "label": "Help" }, "frame": { "x": 10, "y": 120, "w": 120, "h": 40 }, "focus_order": 1 }
                ]
            }] }]
        })
        .to_string(),
    )
    .unwrap();
    let mut h = open_accessibility(course);
    // Safe: slide-title + decorative-interactive (b1). (b1 is decorative so focus-order isn't flagged yet.)
    let pos = h
        .find_text("Fix all (2)")
        .expect("Fix all (2) button should appear");
    h.click_at(pos);
    h.idle_frame();
    h.idle_frame();

    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().title,
        "Welcome"
    );
    assert!(
        !h.editor
            .session
            .course
            .slide("s1")
            .unwrap()
            .object("b1")
            .unwrap()
            .0
            .decorative
    );
    let b1_order = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object("b1")
        .unwrap()
        .0
        .focus_order;
    let b2_order = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object("b2")
        .unwrap()
        .0
        .focus_order;
    assert_ne!(
        b1_order, b2_order,
        "Fix all must also fix the focus-order duplicate it unlocked"
    );
    let msg = h
        .editor
        .ui
        .status_message
        .as_ref()
        .map(|(m, _)| m.as_str())
        .unwrap_or("");
    assert!(msg.starts_with("Fixed 3 things."), "got status: {msg:?}");
}

#[test]
fn one_at_a_time_buttons_fix_each_finding() {
    let course = Course::from_json(
        &json!({
            "schema_version": 1, "id": "c", "title": "Course",
            "scenes": [{ "id": "sc", "title": "S", "slides": [{
                "id": "s1", "title": "One",
                "objects": [
                    { "id": "t1", "kind": { "type": "text", "text": "Tiny", "style": { "size": 11.0 } }, "frame": { "x": 10, "y": 10, "w": 200, "h": 40 } },
                    { "id": "sm", "kind": { "type": "button", "label": "S" }, "frame": { "x": 10, "y": 70, "w": 10, "h": 10 } },
                    { "id": "au", "kind": { "type": "audio", "src": "a.mp3", "autoplay": true, "captions": "a.vtt" }, "frame": { "x": 10, "y": 130, "w": 120, "h": 40 } }
                ]
            }] }]
        })
        .to_string(),
    )
    .unwrap();
    let mut h = open_accessibility(course);
    assert!(h.find_text_containing("Fix all (").is_none());

    let p = h
        .find_text("Make the text 16 px")
        .expect("Make the text 16 px");
    h.click_at(p);
    h.idle_frame();
    if let ObjectKind::Text { style, .. } = &h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object("t1")
        .unwrap()
        .0
        .kind
    {
        assert_eq!(style.size, 16.0);
    } else {
        panic!("expected text");
    }

    let p = h.find_text("Make it larger").expect("Make it larger");
    h.click_at(p);
    h.idle_frame();
    let frame = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object("sm")
        .unwrap()
        .0
        .frame;
    assert!(frame.w >= 24.0 && frame.h >= 24.0);

    let p = h.find_text("Turn off autoplay").expect("Turn off autoplay");
    h.click_at(p);
    h.idle_frame();
    if let ObjectKind::Audio { autoplay, .. } = &h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object("au")
        .unwrap()
        .0
        .kind
    {
        assert!(!*autoplay);
    } else {
        panic!("expected audio");
    }
}

#[test]
fn go_to_buttons_open_dialogs_and_focus_fields() {
    let course = Course::from_json(
        &json!({
            "schema_version": 1, "id": "c", "title": "Course",
            "scenes": [{ "id": "sc", "title": "S", "slides": [{
                "id": "s1", "title": "One",
                "objects": [
                    { "id": "img", "kind": { "type": "image", "src": "p.png", "alt": "" }, "frame": { "x": 10, "y": 10, "w": 100, "h": 100 } },
                    { "id": "btn", "kind": { "type": "button", "label": "" }, "frame": { "x": 150, "y": 10, "w": 120, "h": 40 } },
                    { "id": "vid", "description": "Clip", "kind": { "type": "video", "src": "v.mp4" }, "frame": { "x": 10, "y": 140, "w": 320, "h": 180 } }
                ]
            }] }]
        })
        .to_string(),
    )
    .unwrap();
    let mut h = open_accessibility(course);
    let p = h.find_text("Add alt text…").expect("Add alt text…");
    h.click_at(p);
    h.idle_frame();
    assert!(h.editor.ui.alt.open);
    h.editor.ui.alt.open = false;
    h.idle_frame();

    let p = h.find_text("Add captions…").expect("Add captions…");
    h.click_at(p);
    h.idle_frame();
    assert!(h.editor.ui.captions_editor.open);
    h.editor.ui.captions_editor.open = false;
    h.idle_frame();

    let p = h.find_text("Add description").expect("Add description");
    h.click_at(p);
    h.idle_frame();
    h.idle_frame();
    assert!(!h.editor.ui.show_validation_window);
    assert_eq!(h.editor.selection.object.as_deref(), Some("btn"));
    assert_eq!(
        h.editor.ui.properties_tab,
        crate::properties::PropertiesTab::Object
    );
    assert!(!h.editor.ui.focus_a11y_description);

    // Contrast with a known background opens the Hard-to-read colours dialog.
    let contrast_course = Course::from_json(
        &json!({
            "schema_version": 1, "id": "c", "title": "Course",
            "scenes": [{ "id": "sc", "title": "S", "slides": [{
                "id": "s1", "title": "One",
                "objects": [
                    { "id": "pale", "kind": { "type": "text", "text": "Pale", "style": { "color": "#DDDDDD", "size": 18.0 }, "fill": "#FFFFFF" }, "frame": { "x": 10, "y": 10, "w": 160, "h": 40 } }
                ]
            }] }]
        })
        .to_string(),
    )
    .unwrap();
    let mut h = open_accessibility(contrast_course);
    assert!(
        h.editor
            .ui
            .audit_findings
            .iter()
            .any(|f| f.check == "contrast")
    );
    let p = h.find_text("Fix colours…").expect("Fix colours…");
    h.click_at(p);
    h.idle_frame();
    assert!(h.editor.ui.contrast_fix.open);
}

#[test]
fn empty_slide_without_text_goes_to_slide_and_unfixable_shows_no_disabled_button() {
    let course = Course::from_json(
        &json!({
            "schema_version": 1, "id": "c", "title": "",
            "scenes": [{ "id": "sc", "title": "S", "slides": [{
                "id": "s1", "title": "",
                "objects": [
                    { "id": "lock", "locked": true, "kind": { "type": "button", "label": "L" }, "frame": { "x": 10, "y": 10, "w": 10, "h": 10 } }
                ]
            }] }]
        })
        .to_string(),
    )
    .unwrap();
    let mut h = open_accessibility(course);
    assert!(h.find_text_containing("Fix all (").is_none());
    assert!(h.find_text("Make it larger").is_none());
    let p = h.find_text("Go to slide").expect("Go to slide");
    h.click_at(p);
    h.idle_frame();
    h.idle_frame();
    assert!(!h.editor.ui.show_validation_window);
    assert_eq!(
        h.editor.ui.properties_tab,
        crate::properties::PropertiesTab::Slide
    );
    assert!(!h.editor.ui.focus_slide_title);
}

#[test]
fn accessibility_tab_does_not_recompute_fixes_on_idle_frames() {
    let course = Course::from_json(
        &json!({
            "schema_version": 1, "id": "c", "title": "Course",
            "scenes": [{ "id": "sc", "title": "S", "slides": [{
                "id": "s1", "title": "",
                "objects": [
                    { "id": "pale", "kind": { "type": "text", "text": "Pale", "style": { "color": "#DDDDDD", "size": 18.0 }, "fill": "#FFFFFF" }, "frame": { "x": 10, "y": 10, "w": 160, "h": 40 } }
                ]
            }] }]
        })
        .to_string(),
    )
    .unwrap();
    let mut h = open_accessibility(course);
    crate::guard_counters::reset();
    for _ in 0..5 {
        h.idle_frame();
    }
    assert_eq!(
        crate::guard_counters::audit_fix_computes(),
        0,
        "idle frames in Check course › Accessibility must not recompute audit fixes or contrast pairs"
    );
}

#[test]
fn choice_picture_alt_text_opens_question_panel_not_empty_alt_dialog() {
    let course = Course::from_json(
        &json!({
            "schema_version": 1, "id": "c", "title": "Course",
            "scenes": [{ "id": "sc", "title": "S", "slides": [{
                "id": "q1", "title": "Quiz",
                "question": {
                    "kind": "multiple_choice",
                    "prompt": "Pick one",
                    "choices": [
                        { "id": "a", "text": "Alpha", "correct": true, "picture": { "src": "pic.png", "alt": "" } },
                        { "id": "b", "text": "Beta" }
                    ]
                }
            }] }]
        })
        .to_string(),
    )
    .unwrap();
    let mut h = open_accessibility(course);
    assert!(
        h.find_text("Suggest alt text…").is_none(),
        "Suggest alt text… should not appear when only choice pictures lack alt text"
    );
    let p = h.find_text("Add alt text…").expect("Add alt text…");
    h.click_at(p);
    h.idle_frame();
    assert!(
        !h.editor.ui.alt.open,
        "must not open empty Suggest alt text dialog for a choice picture"
    );
    assert!(!h.editor.ui.show_validation_window);
    assert_eq!(h.editor.ui.bottom_tab, crate::BottomTab::Question);
}

#[test]
fn control_name_clears_hover_edit_state_and_secondary_language_clears_focus_flags() {
    let course = Course::from_json(
        &json!({
            "schema_version": 1, "id": "c", "title": "Course", "language": "en",
            "languages": [{ "tag": "fr" }],
            "scenes": [{ "id": "sc", "title": "S", "slides": [{
                "id": "s1", "title": "",
                "objects": [{
                    "id": "btn",
                    "kind": { "type": "button", "label": "" },
                    "frame": { "x": 10, "y": 10, "w": 120, "h": 40 },
                    "states": [{ "name": "hover" }]
                }]
            }] }]
        })
        .to_string(),
    )
    .unwrap();
    let mut h = open_accessibility(course);
    h.editor.ui.editing_state = Some(crate::ui_state::StateEditSession {
        slide_id: "s1".to_owned(),
        object_id: "btn".to_owned(),
        state_name: "hover".to_owned(),
        selected_extra: None,
    });
    let p = h.find_text("Add description").expect("Add description");
    h.click_at(p);
    h.idle_frame();
    h.idle_frame();
    assert!(
        h.editor.ui.editing_state.is_none(),
        "Add description must leave hover edit-state mode"
    );
    assert!(
        !h.editor.ui.focus_a11y_description,
        "focus_a11y_description must be consumed"
    );

    // Secondary language view where main slide title is empty (NeedsMainLanguage):
    // clicking Go to slide must not leave focus_slide_title stuck true.
    h.editor.show_canvas_language(Some("fr"));
    h.editor.ui.show_validation_window = true;
    h.editor.ui.check_tab = crate::status::CheckTab::Accessibility;
    h.idle_frame();
    let p = h.find_text("Go to slide").expect("Go to slide");
    h.click_at(p);
    h.idle_frame();
    h.idle_frame();
    assert!(
        !h.editor.ui.focus_slide_title,
        "focus_slide_title must not stay stuck when viewing a secondary language"
    );
}

#[test]
fn this_is_fine_moves_finding_to_accepted_and_undo_restores_it() {
    let course = Course::from_json(
        &json!({
            "schema_version": 1, "id": "c", "title": "Course",
            "scenes": [{ "id": "sc", "title": "S", "slides": [{
                "id": "s1", "title": "One",
                "objects": [
                    { "id": "img1", "kind": { "type": "image", "src": "a.png", "alt": "" }, "frame": { "x": 10, "y": 10, "w": 100, "h": 100 } }
                ]
            }] }]
        })
        .to_string(),
    )
    .unwrap();
    let mut h = open_accessibility(course);
    let rev_before = h.editor.session.revision;
    let things_before = crate::status::things_to_check(&h.editor);
    assert_eq!(h.editor.ui.audit_findings.len(), 1);
    assert!(h.editor.ui.audit_accepted.is_empty());
    assert!(h.find_text("Accessibility (1)").is_some());

    let fine_pos = h
        .find_text("This is fine")
        .expect("This is fine button should appear");
    h.click_at(fine_pos);
    h.idle_frame();
    h.idle_frame();

    assert!(
        h.editor.session.revision > rev_before,
        "project must be marked changed"
    );
    assert!(h.editor.ui.audit_findings.is_empty());
    assert_eq!(h.editor.ui.audit_accepted.len(), 1);
    assert_eq!(crate::status::things_to_check(&h.editor), things_before - 1);
    assert!(h.find_text("Accessibility (1)").is_none());

    // Expand folded Accepted (1) section and click Undo.
    let accepted_hdr = h
        .find_text("Accepted (1)")
        .expect("Accepted (1) folded header should appear");
    h.click_at(accepted_hdr);
    h.idle_frame();
    h.idle_frame();

    let undo_pos = h.find_text("Undo").expect("Undo button inside Accepted");
    h.click_at(undo_pos);
    h.idle_frame();
    h.idle_frame();

    assert_eq!(h.editor.ui.audit_findings.len(), 1);
    assert!(h.editor.ui.audit_accepted.is_empty());
}

#[test]
fn this_is_fine_works_on_masters_and_banks_and_undoes_via_edit_undo() {
    let course = Course::from_json(
        &json!({
            "schema_version": 1, "id": "c", "title": "Course",
            "scenes": [{ "id": "sc", "title": "S", "slides": [{
                "id": "s1", "title": "One",
                "objects": []
            }] }],
            "masters": [{
                "id": "m1", "title": "Master",
                "objects": [
                    { "id": "mimg", "kind": { "type": "image", "src": "m.png", "alt": "" }, "frame": { "x": 10, "y": 10, "w": 100, "h": 100 } }
                ]
            }],
            "banks": [{
                "id": "b1", "title": "Bank",
                "slides": [{
                    "id": "bs1", "title": "Bank Slide",
                    "objects": [
                        { "id": "bimg", "kind": { "type": "image", "src": "b.png", "alt": "" }, "frame": { "x": 10, "y": 10, "w": 100, "h": 100 } }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .unwrap();
    let mut h = open_accessibility(course);
    assert_eq!(h.editor.ui.audit_findings.len(), 2);

    // Accept the first finding (master or bank) via "This is fine".
    let fine_pos = h
        .find_text("This is fine")
        .expect("This is fine button should appear");
    h.click_at(fine_pos);
    h.idle_frame();
    h.idle_frame();
    assert_eq!(h.editor.ui.audit_findings.len(), 1);
    assert_eq!(h.editor.ui.audit_accepted.len(), 1);

    // Accept the second finding too.
    let fine_pos = h
        .find_text("This is fine")
        .expect("second This is fine button");
    h.click_at(fine_pos);
    h.idle_frame();
    h.idle_frame();
    assert!(h.editor.ui.audit_findings.is_empty());
    assert_eq!(h.editor.ui.audit_accepted.len(), 2);
    assert!(h.find_text("Accepted (2)").is_some());

    // Single edit.undo restores the last accepted finding.
    h.editor.run("edit.undo", json!({}));
    h.idle_frame();
    h.idle_frame();
    assert_eq!(h.editor.ui.audit_findings.len(), 1);
    assert_eq!(h.editor.ui.audit_accepted.len(), 1);
}

#[test]
fn a_hotspot_finding_opens_the_question_panel() {
    let course = Course::from_json(
        &json!({
            "schema_version": 1, "id": "c", "title": "Course",
            "scenes": [{ "id": "sc", "title": "S", "slides": [{
                "id": "q1", "title": "Quiz",
                "question": {
                    "kind": "hotspot",
                    "prompt": "Pick the door", "choices": [],
                    "regions": [{ "id": "a", "shape": "rect", "x": 10, "y": 10, "w": 90, "h": 90, "correct": true }]
                }
            }] }]
        })
        .to_string(),
    )
    .unwrap();
    let mut h = open_accessibility(course);
    let p = h.find_text("Go to question").expect("Go to question");
    h.click_at(p);
    h.idle_frame();
    assert!(!h.editor.ui.show_validation_window);
    assert_eq!(h.editor.ui.bottom_tab, crate::BottomTab::Question);
}
