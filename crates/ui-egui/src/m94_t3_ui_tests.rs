//! M94 T3: Trigger Editor UI, Trigger Problems / audit warnings, and Preview parity
//! tests for `DoubleClick` and `ClickOutside`.

use crate::BottomTab;
use crate::test_harness::TestHarness;
use crate::triggers::{ActionTag, EventKindTag, TriggerFormState, describe, describe_with_course};
use coursecraft_course::{
    Action, Course, Event as CourseEvent, Severity, Trigger, Value, logic_guard::check_logic_guard,
};
use coursecraft_logic::Player;
use egui::{Event as EguiEvent, Modifiers, PointerButton, Pos2, pos2};

fn make_editor_course() -> Course {
    serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m94-t3-ui",
        "title": "M94 T3 UI",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "scene-1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 60000,
                "objects": [
                    {
                        "id": "btn-a",
                        "name": "Button A",
                        "kind": { "type": "button", "label": "Button A" },
                        "frame": { "x": 100.0, "y": 100.0, "w": 160.0, "h": 60.0 },
                        "states": [{ "name": "hover" }]
                    },
                    {
                        "id": "vid-1",
                        "name": "Intro Video",
                        "kind": { "type": "video", "src": "intro.mp4" },
                        "frame": { "x": 320.0, "y": 100.0, "w": 240.0, "h": 160.0 }
                    },
                    {
                        "id": "card-bg",
                        "name": "Card Background",
                        "group": "grp-card",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#2563EB" },
                        "frame": { "x": 600.0, "y": 100.0, "w": 160.0, "h": 80.0 }
                    }
                ],
                "groups": [{
                    "id": "grp-card",
                    "name": "Card Group",
                    "interactive": true
                }],
                "layers": [{
                    "id": "lay-1",
                    "name": "Popover",
                    "objects": [
                        {
                            "id": "pop-box",
                            "name": "Popover Box",
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#FFFFFF" },
                            "frame": { "x": 400.0, "y": 200.0, "w": 300.0, "h": 180.0 }
                        }
                    ]
                }]
            }, {
                "id": "s2",
                "title": "Slide 2",
                "duration_ms": 5000,
                "objects": []
            }]
        }]
    }))
    .expect("valid course")
}

fn assert_editor_layout_clean_for_event(
    size: (f32, f32),
    tag: EventKindTag,
    label: &str,
    summary_phrase: &str,
) {
    let course = make_editor_course();
    let mut h = TestHarness::new_with_size(course, size);
    h.editor.selection.slide = "s1".into();
    h.editor.selection.layer = None;
    h.idle_frame();

    let slide = h.editor.session.course.slide("s1").expect("s1").clone();
    let mut form = TriggerFormState::new_for_owner(&slide, None, &h.editor.session.course);
    // Pair with ChangeState + video object so both the hover-restore checkbox
    // and the video click-to-pause note would render if not properly gated.
    form.action_tag = ActionTag::ChangeState;
    form.change_state_object = "vid-1".to_owned();
    form.event_tag = tag;
    form.event_object = "vid-1".to_owned();
    h.editor.ui.trigger_form = Some(form);
    h.idle_frame();
    h.idle_frame();

    assert!(
        h.find_text(label).is_some(),
        "{tag:?} label should render at {size:?}"
    );
    assert!(
        h.find_text_containing(summary_phrase).is_some(),
        "live summary should describe {tag:?} at {size:?}"
    );
    assert!(
        h.find_text_containing("built-in click-to-pause").is_none(),
        "video click-to-pause note must not show for {tag:?} at {size:?}"
    );
    assert!(
        h.find_text("Restore when the mouse leaves").is_none(),
        "hover-restore checkbox must not show for {tag:?} with ChangeState at {size:?}"
    );

    let report = h.layout_report(2);
    assert!(
        report.findings.is_empty(),
        "Trigger Editor {tag:?} layout should be clean at {size:?}: {:?}",
        report.findings
    );
}

fn assert_object_picker_and_round_trip(
    h: &mut TestHarness,
    tag: EventKindTag,
    pick_label: &str,
    obj_id: &str,
    expected_phrase: &str,
) {
    let slide = h.editor.session.course.slide("s1").expect("s1").clone();
    let mut form = TriggerFormState::new_for_owner(&slide, None, &h.editor.session.course);
    form.action_tag = ActionTag::HideLayer;
    form.hide_layer_id = Some("lay-1".to_owned());
    form.event_tag = tag;
    form.event_object = "vid-1".to_owned();
    h.editor.ui.trigger_form = Some(form);
    h.idle_frame();
    h.idle_frame();

    // Open the Object picker combo and verify base, layer, and interactive-group entries.
    let btn_a_before = h.find_texts("Button A").len();
    assert!(
        h.find_text("Popover Box (Popover)").is_none(),
        "layer object label should not appear before opening Object picker"
    );
    assert!(
        h.find_text("Card Group (button group)").is_none(),
        "interactive group label should not appear before opening Object picker"
    );
    let combo_pos = h
        .find_text_last("Intro Video")
        .expect("Object picker combo showing Intro Video");
    h.click_at(combo_pos);
    h.idle_frame();

    assert!(
        h.find_texts("Button A").len() > btn_a_before,
        "Object picker popup for {tag:?} must list base object Button A"
    );
    assert!(
        h.find_text("Popover Box (Popover)").is_some(),
        "Object picker popup for {tag:?} must list layer object Popover Box (Popover)"
    );
    assert!(
        h.find_text("Card Group (button group)").is_some(),
        "Object picker popup for {tag:?} must list interactive group Card Group (button group)"
    );

    let item_pos = h
        .find_text_last(pick_label)
        .unwrap_or_else(|| panic!("Object picker item {pick_label:?} for {tag:?}"));
    h.click_at(item_pos);
    h.idle_frame();
    h.idle_frame();

    assert_eq!(
        h.editor
            .ui
            .trigger_form
            .as_ref()
            .expect("form")
            .event_object,
        obj_id,
        "picking {pick_label:?} should set event_object to {obj_id:?}"
    );
    assert!(
        h.find_text_containing(expected_phrase).is_some(),
        "live summary should contain {expected_phrase:?}"
    );

    let built = h
        .editor
        .ui
        .trigger_form
        .as_ref()
        .expect("form")
        .build_trigger(&h.editor.session.course)
        .expect("build trigger");
    assert!(
        describe(&built, &slide).contains(expected_phrase),
        "describe() should contain {expected_phrase:?}: {}",
        describe(&built, &slide)
    );
    assert!(
        describe_with_course(&built, &slide, &h.editor.session.course).contains(expected_phrase)
    );

    let ok_pos = h.find_text("Add").expect("Add button");
    h.click_at(ok_pos);
    h.idle_frame();
    assert!(
        h.editor.ui.trigger_form.is_none(),
        "OK should commit and close Trigger Editor"
    );

    let slide_after = h.editor.session.course.slide("s1").expect("s1");
    let saved = slide_after.triggers.last().expect("saved trigger");
    let reloaded = TriggerFormState::from_existing(
        slide_after.triggers.len() - 1,
        saved,
        slide_after,
        None,
        &h.editor.session.course,
    );
    assert_eq!(reloaded.event_tag, tag);
    assert_eq!(reloaded.event_object, obj_id);
    let rebuilt = reloaded
        .build_trigger(&h.editor.session.course)
        .expect("rebuild");
    assert_eq!(rebuilt.when, saved.when);
}

#[test]
fn m94_t3_editor_picker_lists_double_click_and_click_outside_and_round_trips() {
    let click_pos = EventKindTag::ALL
        .iter()
        .position(|t| *t == EventKindTag::Click)
        .expect("Click in ALL");
    let dbl_pos = EventKindTag::ALL
        .iter()
        .position(|t| *t == EventKindTag::DoubleClick)
        .expect("DoubleClick in ALL");
    let out_pos = EventKindTag::ALL
        .iter()
        .position(|t| *t == EventKindTag::ClickOutside)
        .expect("ClickOutside in ALL");
    assert_eq!(dbl_pos, click_pos + 1, "DoubleClick sits right after Click");
    assert_eq!(
        out_pos,
        click_pos + 2,
        "ClickOutside sits right after DoubleClick"
    );
    assert_eq!(EventKindTag::DoubleClick.name(), "User double-clicks");
    assert_eq!(EventKindTag::ClickOutside.name(), "User clicks outside of");

    for size in [(1280.0, 720.0), (1366.0, 768.0), (1536.0, 864.0)] {
        for (tag, label, summary_phrase) in [
            (
                EventKindTag::DoubleClick,
                "User double-clicks",
                "the user double-clicks Intro Video",
            ),
            (
                EventKindTag::ClickOutside,
                "User clicks outside of",
                "the user clicks outside of Intro Video",
            ),
        ] {
            assert_editor_layout_clean_for_event(size, tag, label, summary_phrase);
        }
    }

    // Exercise the Object picker popup (base objects, layer objects, interactive groups),
    // pick targets via UI for DoubleClick and ClickOutside, commit, and round-trip.
    let course = make_editor_course();
    let mut h = TestHarness::new_with_size(course, (1280.0, 720.0));
    h.editor.selection.slide = "s1".into();
    h.editor.selection.layer = None;
    h.idle_frame();

    for (tag, pick_label, obj_id, expected_phrase) in [
        (
            EventKindTag::DoubleClick,
            "Button A",
            "btn-a",
            "the user double-clicks Button A",
        ),
        (
            EventKindTag::ClickOutside,
            "Popover Box (Popover)",
            "pop-box",
            "the user clicks outside of Popover Box",
        ),
        (
            EventKindTag::ClickOutside,
            "Card Group (button group)",
            "grp-card",
            "the user clicks outside of Card Group",
        ),
    ] {
        assert_object_picker_and_round_trip(&mut h, tag, pick_label, obj_id, expected_phrase);
    }
}

#[test]
fn m94_t3_problems_warns_on_double_click_only_and_clears_with_click_or_key() {
    let mut course = make_editor_course();
    let expected = "Double-click has no keyboard equivalent; add a click or key trigger too.";

    course.scenes[0].slides[0].triggers.push(Trigger {
        when: CourseEvent::DoubleClick {
            object: "btn-a".to_owned(),
        },
        action: Action::JumpToSlide {
            target: coursecraft_course::SlideTarget::Next,
        },
        condition: None,
        disabled: false,
    });

    let val_issues = course.validate();
    assert!(
        val_issues
            .iter()
            .any(|i| i.severity == Severity::Warning && i.message.contains(expected)),
        "course.validate() should warn about DoubleClick-only object: {val_issues:?}"
    );

    let lg_issues = check_logic_guard(&course);
    assert!(
        lg_issues
            .iter()
            .any(|i| i.severity == Severity::Warning && i.message.contains(expected)),
        "check_logic_guard() should warn about DoubleClick-only object: {lg_issues:?}"
    );

    let audit = course.audit();
    assert!(
        audit.findings.iter().any(|i| i.message.contains(expected)),
        "course.audit() should warn about DoubleClick-only object: {:?}",
        audit.findings
    );

    // Exercise the editor UI: Triggers tab attention banner + Check course dialog.
    let mut h = TestHarness::new_with_size(course.clone(), (1280.0, 720.0));
    h.editor.selection.slide = "s1".into();
    h.editor.selection.layer = None;
    h.editor.ui.bottom_tab = BottomTab::Triggers;
    h.editor.refresh_validation();
    h.editor.ui.show_validation_window = true;
    h.idle_frame();
    h.idle_frame();

    assert!(
        h.find_text("1 trigger on this slide needs attention")
            .is_some(),
        "Triggers tab should show attention banner for DoubleClick-only warning"
    );
    assert!(
        h.find_text_containing(expected).is_some(),
        "Check course dialog should render DoubleClick keyboard warning"
    );

    // Adding a Click trigger on the same object clears both UI warnings.
    assert!(
        h.editor
            .run(
                "trigger.add",
                serde_json::json!({
                    "slide": "s1",
                    "trigger": {
                        "when": { "event": "click", "object": "btn-a" },
                        "action": { "action": "jump_to_slide", "target": "next" }
                    }
                }),
            )
            .is_some(),
        "trigger.add Click should succeed"
    );
    h.editor.refresh_validation();
    h.idle_frame();
    h.idle_frame();

    assert!(
        h.find_text_containing("needs attention").is_none(),
        "Triggers tab attention banner should clear after adding Click trigger"
    );
    assert!(
        h.find_text_containing(expected).is_none(),
        "Check course dialog should clear DoubleClick warning after adding Click trigger"
    );
    assert!(
        !h.editor
            .session
            .course
            .validate()
            .iter()
            .any(|i| i.message.contains(expected)),
        "Click trigger should clear validate() warning"
    );
    assert!(
        !check_logic_guard(&h.editor.session.course)
            .iter()
            .any(|i| i.message.contains(expected)),
        "Click trigger should clear check_logic_guard() warning"
    );
    assert!(
        !h.editor
            .session
            .course
            .audit()
            .findings
            .iter()
            .any(|i| i.message.contains(expected)),
        "Click trigger should clear audit() warning"
    );

    // Undo restores the DoubleClick-only warning in the UI.
    assert!(
        h.editor.run("edit.undo", serde_json::json!({})).is_some(),
        "edit.undo should succeed"
    );
    h.editor.refresh_validation();
    h.idle_frame();
    h.idle_frame();

    assert!(
        h.find_text("1 trigger on this slide needs attention")
            .is_some(),
        "undo should restore Triggers tab attention banner"
    );
    assert!(
        h.find_text_containing(expected).is_some(),
        "undo should restore Check course DoubleClick warning"
    );

    // Adding a KeyPressed trigger on the same object clears both UI warnings again.
    assert!(
        h.editor
            .run(
                "trigger.add",
                serde_json::json!({
                    "slide": "s1",
                    "trigger": {
                        "when": { "event": "key_pressed", "key": "k", "object": "btn-a" },
                        "action": { "action": "jump_to_slide", "target": "next" }
                    }
                }),
            )
            .is_some(),
        "trigger.add KeyPressed should succeed"
    );
    h.editor.refresh_validation();
    h.idle_frame();
    h.idle_frame();

    assert!(
        h.find_text_containing("needs attention").is_none(),
        "Triggers tab attention banner should clear after adding KeyPressed trigger"
    );
    assert!(
        h.find_text_containing(expected).is_none(),
        "Check course dialog should clear DoubleClick warning after adding KeyPressed trigger"
    );
    assert!(
        !h.editor
            .session
            .course
            .validate()
            .iter()
            .any(|i| i.message.contains(expected)),
        "KeyPressed trigger should clear validate() warning"
    );
    assert!(
        !check_logic_guard(&h.editor.session.course)
            .iter()
            .any(|i| i.message.contains(expected)),
        "KeyPressed trigger should clear check_logic_guard() warning"
    );
    assert!(
        !h.editor
            .session
            .course
            .audit()
            .findings
            .iter()
            .any(|i| i.message.contains(expected)),
        "KeyPressed trigger should clear audit() warning"
    );
}

fn preview_course_for_events() -> Course {
    serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m94-t3-preview",
        "title": "M94 T3 Preview",
        "slide_size": { "w": 1280, "h": 720 },
        "variables": [
            { "name": "clicks", "value": 0 },
            { "name": "dbls", "value": 0 },
            { "name": "outsides", "value": 0 },
            { "name": "base_hits", "value": 0 }
        ],
        "scenes": [{
            "id": "sc-1",
            "title": "Scene 1",
            "slides": [{
                "id": "s-1",
                "title": "Slide 1",
                "duration_ms": 60000,
                "objects": [
                    {
                        "id": "target",
                        "name": "Target",
                        "kind": { "type": "button", "label": "Target" },
                        "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 80.0 }
                    },
                    {
                        "id": "open-dlg",
                        "name": "Open Dialog",
                        "kind": { "type": "button", "label": "Open Dialog" },
                        "frame": { "x": 100.0, "y": 240.0, "w": 200.0, "h": 60.0 }
                    },
                    {
                        "id": "base-under",
                        "name": "Base Under",
                        "kind": { "type": "button", "label": "Base Under" },
                        "frame": { "x": 900.0, "y": 400.0, "w": 200.0, "h": 80.0 }
                    }
                ],
                "layers": [{
                    "id": "dlg",
                    "name": "Modal",
                    "presentation": "dialog",
                    "hide_other_layers": false,
                    "objects": [{
                        "id": "dlg-box",
                        "name": "Dialog Box",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#FFFFFF" },
                        "frame": { "x": 380.0, "y": 180.0, "w": 420.0, "h": 240.0 }
                    }]
                }],
                "triggers": [
                    {
                        "when": { "event": "click", "object": "target" },
                        "action": { "action": "set_variable", "variable": "clicks", "op": "add", "value": 1 }
                    },
                    {
                        "when": { "event": "double_click", "object": "target" },
                        "action": { "action": "set_variable", "variable": "dbls", "op": "add", "value": 1 }
                    },
                    {
                        "when": { "event": "click_outside", "object": "target" },
                        "action": { "action": "set_variable", "variable": "outsides", "op": "add", "value": 1 }
                    },
                    {
                        "when": { "event": "click", "object": "open-dlg" },
                        "action": { "action": "show_layer", "layer": "dlg" }
                    },
                    {
                        "when": { "event": "click_outside", "object": "dlg-box" },
                        "action": { "action": "hide_layer", "layer": "dlg" }
                    },
                    {
                        "when": { "event": "click", "object": "base-under" },
                        "action": { "action": "set_variable", "variable": "base_hits", "op": "add", "value": 1 }
                    }
                ]
            }]
        }]
    }))
    .expect("valid preview course")
}

fn preview_player(preview: &crate::Preview) -> Player<'_> {
    let state = preview.state.clone().expect("preview state");
    Player::resume(&preview.course, state).expect("resume preview player")
}

fn click_screen(h: &mut TestHarness, pos: Pos2) {
    h.frame(vec![EguiEvent::PointerMoved(pos)]);
    h.frame(vec![EguiEvent::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    }]);
    h.frame(vec![EguiEvent::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    }]);
    h.idle_frame();
}

#[test]
fn m94_t3_preview_window_double_click_and_click_outside_agree_with_player() {
    let course = preview_course_for_events();
    let mut h = TestHarness::new_with_size(course, (1280.0, 800.0));
    h.editor.open_preview();
    for _ in 0..3 {
        h.idle_frame();
    }

    let preview_pt = |h: &TestHarness, sx: f32, sy: f32| -> Pos2 {
        h.editor
            .preview
            .as_ref()
            .and_then(|p| p.view.last_transform())
            .expect("preview transform")
            .to_screen_pos(pos2(sx, sy))
    };

    // 1. Two clicks within 500ms and 8px on `target`: first click fires Click, second fires DoubleClick.
    let target_pt1 = preview_pt(&h, 200.0, 140.0);
    click_screen(&mut h, target_pt1);
    {
        let p = preview_player(h.editor.preview.as_ref().expect("preview"));
        assert_eq!(p.variable("clicks"), Some(&Value::Number(1.0)));
        assert_eq!(p.variable("dbls"), Some(&Value::Number(0.0)));
    }

    h.advance_time(0.2);
    let target_pt2 = pos2(target_pt1.x + 3.0, target_pt1.y + 3.0);
    click_screen(&mut h, target_pt2);
    {
        let p = preview_player(h.editor.preview.as_ref().expect("preview"));
        assert_eq!(p.variable("clicks"), Some(&Value::Number(2.0)));
        assert_eq!(
            p.variable("dbls"),
            Some(&Value::Number(1.0)),
            "second click within 500ms and 8px should fire DoubleClick in Preview"
        );
        assert_eq!(p.variable("outsides"), Some(&Value::Number(0.0)));
    }

    // 2. Click empty slide area -> fires ClickOutside on `target`.
    let empty_pt = preview_pt(&h, 700.0, 100.0);
    click_screen(&mut h, empty_pt);
    {
        let p = preview_player(h.editor.preview.as_ref().expect("preview"));
        assert_eq!(
            p.variable("outsides"),
            Some(&Value::Number(1.0)),
            "clicking empty slide area should fire ClickOutside"
        );
    }

    // 3. Click a Preview chrome control -> does NOT fire ClickOutside.
    let desktop_pos = h.find_text("Desktop").expect("Desktop chrome combo");
    click_screen(&mut h, desktop_pos);
    {
        let p = preview_player(h.editor.preview.as_ref().expect("preview"));
        assert_eq!(
            p.variable("outsides"),
            Some(&Value::Number(1.0)),
            "clicking Preview chrome control must not fire ClickOutside"
        );
    }
    // Close the combo popup by clicking Desktop again.
    let desktop_item = h.find_text("Desktop").expect("Desktop item");
    click_screen(&mut h, desktop_item);

    // 4. Open dialog layer, then click on the dialog scrim over `base-under` -> fires ClickOutside
    //    on `dlg-box` (closing the dialog) without firing `base-under` or `outsides` on `target`.
    let open_dlg_pt = preview_pt(&h, 200.0, 270.0);
    click_screen(&mut h, open_dlg_pt);
    {
        let p = preview_player(h.editor.preview.as_ref().expect("preview"));
        assert_eq!(p.active_dialog_layer_id(), Some("dlg"));
    }

    let scrim_over_base_pt = preview_pt(&h, 1000.0, 440.0);
    click_screen(&mut h, scrim_over_base_pt);
    {
        let p = preview_player(h.editor.preview.as_ref().expect("preview"));
        assert_eq!(
            p.active_dialog_layer_id(),
            None,
            "clicking dialog scrim should fire ClickOutside on dlg-box and close the dialog"
        );
        assert_eq!(
            p.variable("base_hits"),
            Some(&Value::Number(0.0)),
            "dialog scrim click must not reach base-under underneath"
        );
        assert_eq!(
            p.variable("outsides"),
            Some(&Value::Number(1.0)),
            "dialog scrim click must not fire ClickOutside on base-layer target"
        );
    }
}
