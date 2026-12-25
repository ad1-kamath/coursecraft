//! Tests for Milestone 50 step s2: Trigger, state, and variable fixes.

use crate::BottomTab;
use crate::test_harness::TestHarness;
use crate::triggers::{ActionTag, EventKindTag, TriggerFormState, describe_with_course};
use coursecraft_course::{
    Action, Course, Cue, Event, ObjectKind, SlideTarget, Trigger, Value, ValueSource, VarOp,
    VariableDef,
};

fn blank_course() -> Course {
    Course::from_json(
        r##"{
            "schema_version": 1,
            "id": "m50_s2",
            "title": "M50 S2",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Introduction Scene",
                "slides": [
                    { "id": "s1", "title": "Welcome Slide", "duration_ms": 5000 },
                    { "id": "s2", "title": "Quiz Overview", "duration_ms": 5000 }
                ]
            }]
        }"##,
    )
    .expect("valid course")
}

fn course_with_two_buttons_and_media() -> Course {
    Course::from_json(
        r##"{
            "schema_version": 1,
            "id": "m50_s2_objs",
            "title": "M50 S2 Objs",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Introduction Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Welcome Slide",
                    "duration_ms": 5000,
                    "objects": [
                        {
                            "id": "b1",
                            "name": "First",
                            "kind": { "type": "button", "label": "First", "fill": "#2F6FEB" },
                            "frame": { "x": 10, "y": 10, "w": 100, "h": 40 }
                        },
                        {
                            "id": "b2",
                            "name": "Second",
                            "kind": { "type": "button", "label": "Second", "fill": "#2F6FEB" },
                            "frame": { "x": 120, "y": 10, "w": 100, "h": 40 }
                        }
                    ]
                }]
            }]
        }"##,
    )
    .expect("valid course")
}

#[test]
fn m50_s2_triggers_tab_keeps_execution_order_and_allows_up_down_when_selected() {
    let mut c = course_with_two_buttons_and_media();
    let slide = &mut c.scenes[0].slides[0];
    slide.triggers.push(Trigger {
        when: Event::Click {
            object: "b1".into(),
        },
        condition: None,
        action: Action::PauseTimeline { timeline: None },
        disabled: false,
    });
    slide.triggers.push(Trigger {
        when: Event::Click {
            object: "b2".into(),
        },
        condition: None,
        action: Action::ResumeTimeline { timeline: None },
        disabled: false,
    });
    slide.triggers.push(Trigger {
        when: Event::Click {
            object: "b1".into(),
        },
        condition: None,
        action: Action::PrintSlide,
        disabled: false,
    });

    let mut h = TestHarness::new_with_size(c, (1280.0, 800.0));
    h.editor.selection.slide = "s1".into();
    h.editor.selection.object = Some("b2".into());
    h.editor.ui.bottom_tab = BottomTab::Triggers;
    h.idle_frame();
    h.idle_frame();

    let y1 = h
        .find_trigger_row("Pause timeline when the user clicks First")
        .expect("row 1")
        .y;
    let y2 = h
        .find_trigger_row("Resume timeline when the user clicks Second")
        .expect("row 2")
        .y;
    let y3 = h
        .find_trigger_row("Print slide when the user clicks First")
        .expect("row 3")
        .y;
    assert!(y1 < y2 && y2 < y3, "y1={y1} y2={y2} y3={y3}");

    // Verify row numbers stay in execution order (1., 2., 3.).
    let n1 = h.find_text("1.").expect("row number 1.").y;
    let n2 = h.find_text("2.").expect("row number 2.").y;
    let n3 = h.find_text("3.").expect("row number 3.").y;
    assert!(n1 < n2 && n2 < n3, "n1={n1} n2={n2} n3={n3}");

    // Hover the middle row to show action buttons, then click Move trigger up (ArrowUp).
    let row2_pos = h
        .find_trigger_row("Resume timeline when the user clicks Second")
        .expect("row 2");
    h.hover_at(row2_pos);
    let up_pos = h
        .find_icon(coursecraft_render::Icon::ArrowUp)
        .expect("Move trigger up icon should appear for middle row");
    h.click_at(up_pos);
    h.idle_frame();
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers[0].action,
        Action::ResumeTimeline { timeline: None },
        "middle row should move up past unselected row"
    );

    // Move it back down (ArrowDown) past the unselected row.
    let row0_pos = h
        .find_trigger_row("Resume timeline when the user clicks Second")
        .expect("moved row at index 0");
    h.hover_at(row0_pos);
    let down_pos = h
        .find_icon(coursecraft_render::Icon::ArrowDown)
        .expect("Move trigger down icon should appear");
    h.click_at(down_pos);
    h.idle_frame();
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers[1].action,
        Action::ResumeTimeline { timeline: None },
        "selected row should move down past unselected row"
    );

    // The whole sentence is in the row, so there is no tooltip that repeats it.
    let enabled_pos = h
        .find_trigger_row("Pause timeline when the user clicks First")
        .expect("enabled row");
    h.hover_at(enabled_pos);
    assert_eq!(h.probe_tooltip(enabled_pos), None);

    // Double-clicking the label opens the trigger editor.
    h.double_click_at(enabled_pos);
    h.idle_frame();
    assert!(
        h.editor.ui.trigger_form.is_some(),
        "double-clicking trigger label should open the trigger editor"
    );
    h.editor.ui.trigger_form = None;

    // A disabled row still shows its whole sentence.
    h.editor.session.course.scenes[0].slides[0].triggers[0].disabled = true;
    h.hover_at(egui::pos2(0.0, 0.0));
    h.find_trigger_row("Pause timeline when the user clicks First")
        .expect("disabled row");
    assert!(h.find_text("Off").is_some());
}

#[test]
fn m50_s2_trigger_descriptions_show_slide_scene_titles_and_cue_names() {
    let mut c = Course::from_json(
        r##"{
            "schema_version": 1,
            "id": "m50_s2_desc",
            "title": "M50 S2 Desc",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Introduction Scene",
                "slides": [
                    {
                        "id": "s1",
                        "title": "Welcome Slide",
                        "duration_ms": 5000,
                        "objects": [{
                            "id": "vid1",
                            "name": "Demo Video",
                            "kind": { "type": "video", "src": "clip.mp4" },
                            "frame": { "x": 0, "y": 0, "w": 320, "h": 180 }
                        }]
                    },
                    { "id": "s2", "title": "Quiz Overview", "duration_ms": 5000 }
                ]
            }]
        }"##,
    )
    .expect("valid course");
    let slide = &mut c.scenes[0].slides[0];
    if let ObjectKind::Video { cues, .. } = &mut slide.objects[0].kind {
        cues.push(Cue {
            id: "cue_1".into(),
            at_ms: 1500.0,
            name: "Intro Beat".into(),
            pause: false,
        });
    }

    let jump_slide = Trigger {
        when: Event::TimelineStarts { layer: None },
        condition: None,
        action: Action::JumpToSlide {
            target: SlideTarget::Id("s2".into()),
        },
        disabled: false,
    };
    let jump_scene = Trigger {
        when: Event::TimelineStarts { layer: None },
        condition: None,
        action: Action::JumpToSlide {
            target: SlideTarget::Scene("sc1".into()),
        },
        disabled: false,
    };
    let lightbox = Trigger {
        when: Event::CueReached {
            object: "vid1".into(),
            cue: "cue_1".into(),
        },
        condition: None,
        action: Action::LightboxSlide { slide: "s2".into() },
        disabled: false,
    };

    let slide = &c.scenes[0].slides[0];
    let d1 = describe_with_course(&jump_slide, slide, &c);
    let d2 = describe_with_course(&jump_scene, slide, &c);
    let d3 = describe_with_course(&lightbox, slide, &c);

    assert!(d1.contains("Jump to slide Quiz Overview"), "got: {d1}");
    assert!(d2.contains("Jump to scene Introduction Scene"), "got: {d2}");
    assert!(
        d3.contains("Show slide Quiz Overview in a lightbox"),
        "got: {d3}"
    );
    assert!(
        d3.contains("cue \"Intro Beat\" is reached on Demo Video"),
        "got: {d3}"
    );
}

#[test]
fn m50_s2_layer_empty_state_and_dynamic_bool_checkbox_labels() {
    let c = Course::from_json(
        r##"{
            "schema_version": 1,
            "id": "m50_s2_layer",
            "title": "M50 S2 Layer",
            "slide_size": { "w": 1280, "h": 720 },
            "variables": [{ "name": "flag", "value": true }],
            "scenes": [{
                "id": "sc1",
                "title": "Scene 1",
                "slides": [{
                    "id": "s1",
                    "title": "Slide 1",
                    "duration_ms": 5000,
                    "layers": [{ "id": "l1", "name": "Feedback" }]
                }]
            }]
        }"##,
    )
    .expect("valid course");

    let mut h = TestHarness::new_with_size(c, (1280.0, 800.0));
    h.editor.selection.slide = "s1".into();
    h.editor.selection.layer = Some("l1".into());
    h.editor.ui.bottom_tab = BottomTab::Triggers;
    h.idle_frame();
    h.idle_frame();

    assert!(
        h.find_text_containing("No triggers on this layer yet.")
            .is_some(),
        "layer empty state should say 'on this layer yet'"
    );

    let slide = h.editor.session.course.slide("s1").unwrap();
    let mut form = TriggerFormState::new_for_owner(slide, Some("l1"), &h.editor.session.course);
    form.action_tag = ActionTag::SetVariable;
    form.set_var_name = "flag".into();
    form.set_var_op = VarOp::Assign;
    form.set_var_use_var = false;
    form.set_var_val_bool = true;
    h.editor.ui.trigger_form = Some(form);
    h.idle_frame();
    h.idle_frame();

    assert!(
        h.find_text("True").is_some(),
        "expected dynamic 'True' label"
    );
    assert!(
        h.find_text("true / false").is_none(),
        "static 'true / false' label must be gone"
    );

    // Flip to false and also enable a Compare bool condition to check both dynamic labels.
    if let Some(ref mut f) = h.editor.ui.trigger_form {
        f.set_var_val_bool = false;
        f.condition_enabled = true;
        f.condition_root = crate::triggers::ConditionNode::Compare {
            variable: "flag".into(),
            op: coursecraft_course::CmpOp::Eq,
            value: ValueSource::Constant(Value::Bool(true)),
        };
    }
    h.idle_frame();
    h.idle_frame();

    assert!(
        h.find_text("False").is_some(),
        "expected dynamic 'False' label for SetVariable"
    );
    assert!(
        h.find_text("True").is_some(),
        "expected dynamic 'True' label for Compare condition"
    );
    assert!(
        h.find_text("true / false").is_none(),
        "static 'true / false' label must be gone in Compare condition too"
    );
}

#[test]
fn m50_s2_media_and_marker_pickers_filter_and_timer_remaining_listed() {
    let c = Course::from_json(
        r##"{
            "schema_version": 1,
            "id": "m50_s2_pickers",
            "title": "M50 S2 Pickers",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene 1",
                "slides": [{
                    "id": "s1",
                    "title": "Slide 1",
                    "duration_ms": 5000,
                    "objects": [
                        {
                            "id": "btn1",
                            "name": "Plain Button Object",
                            "kind": { "type": "button", "label": "CanvasBtn", "fill": "#2F6FEB" },
                            "frame": { "x": 10, "y": 10, "w": 100, "h": 40 }
                        },
                        {
                            "id": "aud1",
                            "name": "Narration Audio",
                            "kind": { "type": "audio", "src": "sound.mp3" },
                            "frame": { "x": 0, "y": 0, "w": 100, "h": 40 }
                        },
                        {
                            "id": "mrk1",
                            "name": "Info Marker",
                            "kind": { "type": "marker", "title": "Info", "body": "Details" },
                            "frame": { "x": 20, "y": 20, "w": 32, "h": 32 }
                        },
                        {
                            "id": "tmr1",
                            "name": "Countdown",
                            "kind": { "type": "timer", "duration_ms": 10000 },
                            "frame": { "x": 0, "y": 0, "w": 100, "h": 40 }
                        }
                    ]
                }]
            }]
        }"##,
    )
    .expect("valid course");

    let slide = c.slide("s1").unwrap();
    let form = TriggerFormState::new_for_owner(slide, None, &c);
    assert_eq!(
        form.media_object, "aud1",
        "media_object should default to first media object, not Plain Button"
    );

    let mut h = TestHarness::new_with_size(c, (1280.0, 800.0));
    h.editor.selection.slide = "s1".into();
    let slide = h.editor.session.course.slide("s1").unwrap();
    let mut form = TriggerFormState::new_for_owner(slide, None, &h.editor.session.course);
    form.action_tag = ActionTag::PlayMedia;
    form.media_object = "btn1".into();
    form.event_tag = EventKindTag::MarkerOpened;
    form.event_object = "btn1".into();
    h.editor.ui.trigger_form = Some(form);
    h.idle_frame();
    h.idle_frame();

    let updated = h.editor.ui.trigger_form.as_ref().unwrap();
    assert_eq!(updated.media_object, "aud1");
    assert_eq!(updated.event_object, "mrk1");

    // Open PlayMedia combo and verify Plain Button Object is filtered out.
    let plain_before = h.find_texts("Plain Button Object").len();
    let media_combo = h
        .find_text("Narration Audio")
        .expect("PlayMedia combo selected text");
    h.click_at(media_combo);
    h.idle_frame();
    assert_eq!(
        h.find_texts("Plain Button Object").len(),
        plain_before,
        "PlayMedia dropdown must exclude non-media objects"
    );
    // Close popup by clicking combo again.
    h.click_at(media_combo);
    h.idle_frame();

    // Open MarkerOpened combo and verify Plain Button Object is filtered out.
    let marker_combo = h
        .find_text("Info Marker")
        .expect("MarkerOpened combo selected text");
    h.click_at(marker_combo);
    h.idle_frame();
    assert_eq!(
        h.find_texts("Plain Button Object").len(),
        plain_before,
        "MarkerOpened dropdown must exclude non-marker objects"
    );
    h.click_at(marker_combo);
    h.idle_frame();

    // MediaEnds auto-selects valid media when event_object is a non-media button.
    if let Some(ref mut f) = h.editor.ui.trigger_form {
        f.event_tag = EventKindTag::MediaEnds;
        f.event_object = "btn1".into();
    }
    h.idle_frame();
    assert_eq!(
        h.editor.ui.trigger_form.as_ref().unwrap().event_object,
        "aud1",
        "MediaEnds should auto-select first valid media object"
    );

    // VariableChanges defaults to and lists Timer.tmr1.Remaining when no custom vars exist.
    if let Some(ref mut f) = h.editor.ui.trigger_form {
        f.event_tag = EventKindTag::VariableChanges;
        f.event_var.clear();
        f.condition_enabled = true;
        f.condition_root = crate::triggers::ConditionNode::Compare {
            variable: "Timer.tmr1.Remaining".into(),
            op: coursecraft_course::CmpOp::Le,
            value: ValueSource::Constant(Value::Number(5.0)),
        };
    }
    h.idle_frame();
    h.idle_frame();

    let updated = h.editor.ui.trigger_form.as_ref().unwrap();
    assert_eq!(
        updated.event_var, "Timer.tmr1.Remaining",
        "VariableChanges should pick Timer.tmr1.Remaining"
    );
    assert!(
        matches!(
            updated.condition_root,
            crate::triggers::ConditionNode::Compare {
                op: coursecraft_course::CmpOp::Le,
                ..
            }
        ),
        "Timer.tmr1.Remaining in Compare must resolve as Number and keep <= op"
    );

    // SetVariable source picker lists Timer.tmr1.Remaining; target picker does not.
    h.editor.session.course.variables.push(VariableDef {
        name: "rem".into(),
        value: Value::Number(0.0),
    });
    if let Some(ref mut f) = h.editor.ui.trigger_form {
        f.action_tag = ActionTag::SetVariable;
        f.set_var_name = "rem".into();
        f.set_var_op = VarOp::Assign;
        f.set_var_use_var = true;
        f.set_var_src_var = "Course.SlideNumber".into();
        f.event_tag = EventKindTag::Click;
        f.condition_enabled = false;
    }
    h.idle_frame();
    let target_combo = h.find_text("rem").expect("SetVariable target combo");
    h.click_at(target_combo);
    h.idle_frame();
    assert!(
        h.find_text("Timer.tmr1.Remaining").is_none(),
        "SetVariable target combo must NOT list read-only Timer.tmr1.Remaining"
    );
    h.press(egui::Key::Escape, egui::Modifiers::NONE);
    h.idle_frame();

    let src_combo = h
        .find_text("Course.SlideNumber")
        .expect("SetVariable source combo");
    h.click_at(src_combo);
    h.idle_frame();
    let popup_item = h
        .find_text("Course.TotalSlides")
        .expect("SetVariable source popup should list built-ins");
    // Timers come after every built-in: scroll to the end of the list.
    let mut timer_item = None;
    for _ in 0..20 {
        timer_item = h.find_text("Timer.tmr1.Remaining");
        if timer_item.is_some() {
            break;
        }
        h.scroll_over(popup_item, -600.0);
        h.idle_frame();
    }
    let timer_item = timer_item.expect("SetVariable source combo must list Timer.tmr1.Remaining");
    h.click_at(timer_item);
    h.idle_frame();
    assert_eq!(
        h.editor.ui.trigger_form.as_ref().unwrap().set_var_src_var,
        "Timer.tmr1.Remaining"
    );
}

#[test]
fn m50_s2_state_delete_blocker_checks_interactive_group_triggers() {
    let c = Course::from_json(
        r##"{
            "schema_version": 1,
            "id": "m50_s2_grp",
            "title": "M50 S2 Grp",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene 1",
                "slides": [{
                    "id": "s1",
                    "title": "Slide 1",
                    "duration_ms": 5000,
                    "objects": [
                        {
                            "id": "b1",
                            "name": "One",
                            "group": "grp1",
                            "kind": { "type": "button", "label": "One", "fill": "#2F6FEB" },
                            "frame": { "x": 10, "y": 10, "w": 100, "h": 40 },
                            "states": [{ "name": "active" }]
                        },
                        {
                            "id": "b2",
                            "name": "Two",
                            "group": "grp1",
                            "kind": { "type": "button", "label": "Two", "fill": "#2F6FEB" },
                            "frame": { "x": 120, "y": 10, "w": 100, "h": 40 }
                        }
                    ],
                    "groups": [{
                        "id": "grp1",
                        "name": "Card",
                        "interactive": true
                    }],
                    "triggers": [{
                        "when": { "event": "click", "object": "b2" },
                        "action": { "action": "change_state", "object": "grp1", "state": "active" }
                    }]
                }]
            }]
        }"##,
    )
    .expect("valid course");

    let slide = c.slide("s1").unwrap();
    let blocker = crate::states::state_delete_blocker(slide, "b1", "active", "normal");
    assert_eq!(
        blocker.as_deref(),
        Some("Cannot delete 'active': referenced by a trigger")
    );
}

#[test]
fn m50_s2_variables_add_rejects_spaces_without_wiping_input() {
    let mut c = blank_course();
    c.variables.push(VariableDef {
        name: "score".into(),
        value: Value::Number(0.0),
    });

    let mut h = TestHarness::new_with_size(c, (1280.0, 800.0));
    h.editor.ui.bottom_tab = BottomTab::Variables;
    h.editor.ui.variables.adding = true;
    h.editor.ui.variables.new_name = "bad name".into();
    h.idle_frame();
    h.idle_frame();

    assert!(
        h.find_text("Use only letters, numbers, '_' or '-'")
            .is_some(),
        "inline validation hint should appear for space in variable name"
    );
    let add_pos = h.find_text("Add").expect("Add button should exist");
    h.click_at(add_pos);
    h.idle_frame();
    assert_eq!(h.editor.ui.variables.new_name, "bad name");
    assert_eq!(h.editor.session.course.variables.len(), 1);

    // Built-in names and over-length names are also rejected without clearing.
    h.editor.ui.variables.new_name = "a".repeat(129);
    h.idle_frame();
    assert!(
        h.find_text("Variable name must be 128 characters or fewer")
            .is_some(),
        "over-length variable name should show length hint"
    );
    let add_pos = h.find_text("Add").expect("Add button");
    h.click_at(add_pos);
    h.idle_frame();
    assert_eq!(h.editor.ui.variables.new_name.len(), 129);
    assert_eq!(h.editor.session.course.variables.len(), 1);

    // On a course without variables the same form also blocks invalid names without wiping input.
    h.editor.session.course.variables.clear();
    h.editor.ui.variables.new_name = "bad name".into();
    h.idle_frame();
    h.idle_frame();
    let empty_add_pos = h.find_text("Add").expect("Add button without variables");
    let tip = h
        .probe_tooltip(empty_add_pos)
        .expect("disabled Add button should show validation tooltip");
    assert_eq!(tip, "Use only letters, numbers, '_' or '-'");
    h.click_at(empty_add_pos);
    h.idle_frame();
    assert_eq!(h.editor.ui.variables.new_name, "bad name");
    assert!(h.editor.session.course.variables.is_empty());
}

#[test]
fn m50_s2_check_course_trigger_link_opens_triggers_tab() {
    let mut c = blank_course();
    c.scenes[0].slides[0].triggers.push(Trigger {
        when: Event::Click {
            object: "missing_obj".into(),
        },
        condition: None,
        action: Action::PauseTimeline { timeline: None },
        disabled: false,
    });

    let mut h = TestHarness::new_with_size(c, (1280.0, 800.0));
    h.editor.ui.bottom_tab = BottomTab::Timeline;
    h.editor.ui.show_validation_window = true;
    h.idle_frame();
    h.idle_frame();

    let issue_pos = h
        .find_text_containing("missing_obj")
        .expect("broken trigger issue in Check Course dialog");
    h.click_at(issue_pos);
    h.idle_frame();
    h.idle_frame();

    assert_eq!(h.editor.ui.bottom_tab, BottomTab::Triggers);
}
