//! Tests for Step 4 (faster trigger authoring):
//! selected object default, double-click to edit, Esc/Cmd+Enter keys,
//! filter and grouping, and trigger reordering with undo.

use crate::BottomTab;
use crate::test_harness::TestHarness;
use crate::triggers::describe;
use coursecraft_course::{Action, Course, Event, SlideTarget, Trigger};
use egui::{Key, Modifiers};

fn hello() -> Course {
    let json = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/hello-course/course.json"
    ))
    .expect("hello course");
    Course::from_json(&json).expect("valid course")
}

fn open_triggers_tab(harness: &mut TestHarness) {
    harness.editor.ui.bottom_tab = BottomTab::Triggers;
    harness.idle_frame();
    harness.idle_frame();
}

#[test]
fn new_trigger_defaults_to_selected_object() {
    let mut harness = TestHarness::new_with_size(hello(), (1280.0, 800.0));
    harness.editor.selection.slide = "s-intro".into();
    let slide = harness
        .editor
        .session
        .course
        .slide("s-intro")
        .expect("s-intro");
    assert!(
        slide.objects.len() >= 2,
        "hello-course s-intro needs at least 2 objects"
    );
    let second_obj_id = slide.objects[1].id.clone();
    assert_ne!(slide.objects[0].id, second_obj_id);

    harness.editor.selection.object = Some(second_obj_id.clone());
    open_triggers_tab(&mut harness);

    let add_btn = harness
        .find_text("+ Add trigger")
        .expect("+ Add trigger button");
    harness.click_at(add_btn);
    harness.idle_frame();

    let form = harness
        .editor
        .ui
        .trigger_form
        .as_ref()
        .expect("trigger editor opened");
    assert_eq!(form.event_object, second_obj_id);
}

#[test]
fn double_click_opens_trigger_editor() {
    let mut harness = TestHarness::new_with_size(hello(), (1280.0, 800.0));
    harness.editor.selection.slide = "s-intro".into();
    open_triggers_tab(&mut harness);

    let slide = harness
        .editor
        .session
        .course
        .slide("s-intro")
        .expect("s-intro")
        .clone();
    assert!(!slide.triggers.is_empty(), "s-intro has triggers");
    let first_desc = describe(&slide.triggers[0], &slide);

    let row_pos = harness
        .find_trigger_row(&first_desc)
        .expect("first trigger row");
    harness.click_at(row_pos);
    harness.click_at(row_pos);
    harness.idle_frame();

    let form = harness
        .editor
        .ui
        .trigger_form
        .as_ref()
        .expect("double-click opens trigger editor");
    assert_eq!(form.editing_index, Some(0));
}

#[test]
fn esc_closes_trigger_editor_without_saving() {
    let mut harness = TestHarness::new_with_size(hello(), (1280.0, 800.0));
    harness.editor.selection.slide = "s-intro".into();
    let rev_before = harness.editor.session.revision;
    let count_before = harness
        .editor
        .session
        .course
        .slide("s-intro")
        .expect("s-intro")
        .triggers
        .len();

    open_triggers_tab(&mut harness);
    let add_btn = harness
        .find_text("+ Add trigger")
        .expect("+ Add trigger button");
    harness.click_at(add_btn);
    harness.idle_frame();
    assert!(harness.editor.ui.trigger_form.is_some());

    // Open the event combo popup first; Esc should close only the popup, not the dialog.
    // The actions are a list at the side, without a popup.
    let combo_pos = harness.find_text("User clicks").expect("event combo");
    harness.click_at(combo_pos);
    harness.idle_frame();
    assert!(egui::Popup::is_any_open(&harness.ctx));

    harness.press(Key::Escape, Modifiers::NONE);
    harness.idle_frame();
    assert!(
        harness.editor.ui.trigger_form.is_some(),
        "Esc closed the combo popup, leaving the trigger editor open"
    );

    // Second Esc (with no popup open) closes the trigger editor without saving.
    harness.press(Key::Escape, Modifiers::NONE);
    harness.idle_frame();
    assert!(harness.editor.ui.trigger_form.is_none());
    assert_eq!(harness.editor.session.revision, rev_before);
    let count_after = harness
        .editor
        .session
        .course
        .slide("s-intro")
        .expect("s-intro")
        .triggers
        .len();
    assert_eq!(count_after, count_before);
}

#[test]
fn cmd_enter_saves_trigger_editor() {
    let mut harness = TestHarness::new_with_size(hello(), (1280.0, 800.0));
    harness.editor.selection.slide = "s-intro".into();
    let count_before = harness
        .editor
        .session
        .course
        .slide("s-intro")
        .expect("s-intro")
        .triggers
        .len();

    open_triggers_tab(&mut harness);
    let add_btn = harness
        .find_text("+ Add trigger")
        .expect("+ Add trigger button");
    harness.click_at(add_btn);
    harness.idle_frame();
    // A new trigger starts without an object: choose one.
    harness
        .editor
        .ui
        .trigger_form
        .as_mut()
        .expect("form")
        .event_object = "btn-start".into();
    assert!(harness.editor.ui.trigger_form.is_some());

    harness.press(Key::Enter, Modifiers::COMMAND);
    harness.idle_frame();

    assert!(
        harness.editor.ui.trigger_form.is_none(),
        "Cmd+Enter saves and closes the trigger editor"
    );
    let count_after = harness
        .editor
        .session
        .course
        .slide("s-intro")
        .expect("s-intro")
        .triggers
        .len();
    assert_eq!(count_after, count_before + 1);
}

#[test]
fn filter_hides_non_matching_rows() {
    let mut harness = TestHarness::new_with_size(hello(), (1280.0, 800.0));
    harness.editor.selection.slide = "s-intro".into();

    // Ensure two distinct triggers exist on s-intro.
    let extra = Trigger {
        when: Event::TimelineStarts { layer: None },
        condition: None,
        action: Action::JumpToSlide {
            target: SlideTarget::Previous,
        },
        disabled: false,
    };
    harness.editor.run(
        "trigger.add",
        serde_json::json!({ "slide": "s-intro", "trigger": extra }),
    );
    open_triggers_tab(&mut harness);

    let slide = harness
        .editor
        .session
        .course
        .slide("s-intro")
        .expect("s-intro")
        .clone();
    let click_desc = describe(&slide.triggers[0], &slide);
    let timeline_desc = describe(slide.triggers.last().expect("added trigger"), &slide);

    assert!(harness.find_trigger_row(&click_desc).is_some());
    assert!(harness.find_trigger_row(&timeline_desc).is_some());

    harness.editor.ui.triggers.filter = "PREVIOUS".to_owned();
    harness.idle_frame();

    assert!(
        harness.find_trigger_row(&timeline_desc).is_some(),
        "matching trigger stays visible (case-insensitive)"
    );
    assert!(
        harness.find_trigger_row(&click_desc).is_none(),
        "non-matching trigger is hidden"
    );
}

#[test]
fn moving_trigger_down_changes_order_and_undo_restores_it() {
    let mut harness = TestHarness::new_with_size(hello(), (1280.0, 800.0));
    harness.editor.selection.slide = "s-intro".into();

    let extra = Trigger {
        when: Event::TimelineStarts { layer: None },
        condition: None,
        action: Action::JumpToSlide {
            target: SlideTarget::Previous,
        },
        disabled: false,
    };
    harness.editor.run(
        "trigger.add",
        serde_json::json!({ "slide": "s-intro", "trigger": extra }),
    );
    open_triggers_tab(&mut harness);

    let original_triggers = harness
        .editor
        .session
        .course
        .slide("s-intro")
        .expect("s-intro")
        .triggers
        .clone();
    assert!(original_triggers.len() >= 2);
    let slide = harness
        .editor
        .session
        .course
        .slide("s-intro")
        .expect("s-intro")
        .clone();
    let first_desc = describe(&original_triggers[0], &slide);

    // Click the first row to make it active and reveal its action buttons.
    let row_pos = harness
        .find_trigger_row(&first_desc)
        .expect("first trigger row");
    harness.click_at(row_pos);
    harness.idle_frame();

    let down_btn = harness
        .find_icon(coursecraft_render::Icon::ArrowDown)
        .expect("move down button");
    harness.click_at(down_btn);
    harness.idle_frame();

    let moved_triggers = &harness
        .editor
        .session
        .course
        .slide("s-intro")
        .expect("s-intro")
        .triggers;
    assert_eq!(moved_triggers[0], original_triggers[1]);
    assert_eq!(moved_triggers[1], original_triggers[0]);

    // Undo restores the original order.
    assert!(harness.editor.session.undo().is_ok());
    harness.idle_frame();
    let restored_triggers = &harness
        .editor
        .session
        .course
        .slide("s-intro")
        .expect("s-intro")
        .triggers;
    assert_eq!(restored_triggers, &original_triggers);
}

#[test]
fn m90_t4_trigger_dialog_opens_for_new_and_edit_with_live_summary() {
    let mut harness = TestHarness::new_with_size(hello(), (1280.0, 800.0));
    harness.editor.selection.slide = "s-intro".into();
    let count_before = harness
        .editor
        .session
        .course
        .slide("s-intro")
        .expect("s-intro")
        .triggers
        .len();

    open_triggers_tab(&mut harness);
    let add_btn = harness
        .find_text("+ Add trigger")
        .expect("+ Add trigger button");
    harness.click_at(add_btn);
    harness.idle_frame();

    assert!(harness.find_text("New trigger").is_some());
    assert!(harness.find_text("Trigger summary").is_some());
    assert!(harness.find_text_containing("Jump to next slide").is_some());

    // Change action to Exit course and event to Timeline starts; live summary updates.
    {
        let form = harness
            .editor
            .ui
            .trigger_form
            .as_mut()
            .expect("trigger form open");
        form.action_tag = crate::triggers::ActionTag::ExitCourse;
        form.event_tag = crate::triggers::EventKindTag::TimelineStarts;
    }
    harness.idle_frame();
    let expected_start = {
        let slide = harness
            .editor
            .session
            .course
            .slide("s-intro")
            .expect("s-intro");
        crate::triggers::describe_with_course(
            &Trigger {
                action: Action::ExitCourse,
                when: Event::TimelineStarts { layer: None },
                condition: None,
                disabled: false,
            },
            slide,
            &harness.editor.session.course,
        )
    };
    assert!(
        harness.find_text_containing(&expected_start).is_some(),
        "Live summary should reflect {expected_start:?}"
    );

    let ok_btn = harness.find_text("Add").expect("primary button");
    harness.click_at(ok_btn);
    harness.idle_frame();
    assert!(harness.editor.ui.trigger_form.is_none());

    let triggers = &harness
        .editor
        .session
        .course
        .slide("s-intro")
        .expect("s-intro")
        .triggers;
    assert_eq!(triggers.len(), count_before + 1);
    assert_eq!(triggers[count_before].action, Action::ExitCourse);

    // Reopen the newly created trigger for editing via the Edit button.
    harness.editor.ui.triggers.filter = "Exit course".to_owned();
    harness.idle_frame();
    let row_pos = harness
        .find_trigger_row(&expected_start)
        .expect("new trigger row");
    harness.click_at(row_pos);
    harness.idle_frame();
    let edit_btn = harness
        .find_icon(coursecraft_render::Icon::PencilSimple)
        .expect("edit trigger button");
    harness.click_at(edit_btn);
    harness.idle_frame();
    assert!(harness.find_text("Edit trigger").is_some());
    assert!(harness.find_text_containing(&expected_start).is_some());

    {
        let form = harness
            .editor
            .ui
            .trigger_form
            .as_mut()
            .expect("edit form open");
        form.event_tag = crate::triggers::EventKindTag::TimelineEnds;
    }
    harness.idle_frame();
    let expected_end = {
        let slide = harness
            .editor
            .session
            .course
            .slide("s-intro")
            .expect("s-intro");
        crate::triggers::describe_with_course(
            &Trigger {
                action: Action::ExitCourse,
                when: Event::TimelineEnds { layer: None },
                condition: None,
                disabled: false,
            },
            slide,
            &harness.editor.session.course,
        )
    };
    assert!(
        harness.find_text_containing(&expected_end).is_some(),
        "Live summary should update to {expected_end:?}"
    );

    let ok_btn = harness.find_text("Save").expect("primary button");
    harness.click_at(ok_btn);
    harness.idle_frame();
    let updated = &harness
        .editor
        .session
        .course
        .slide("s-intro")
        .expect("s-intro")
        .triggers[count_before];
    assert_eq!(
        updated.when,
        Event::TimelineEnds { layer: None },
        "trigger.update should commit edited event"
    );
}

#[test]
fn m90_t4_trigger_dialog_pause_timeline_target_round_trip() {
    let mut harness = TestHarness::new_with_size(hello(), (1280.0, 800.0));
    harness.editor.selection.slide = "s-intro".into();
    harness
        .editor
        .run(
            "layer.add",
            serde_json::json!({ "slide": "s-intro", "name": "Hint Layer" }),
        )
        .expect("add layer");
    harness.editor.selection.layer = None;
    let layer_id = harness
        .editor
        .session
        .course
        .slide("s-intro")
        .expect("s-intro")
        .layers
        .last()
        .expect("added layer")
        .id
        .clone();
    let count_before = harness
        .editor
        .session
        .course
        .slide("s-intro")
        .expect("s-intro")
        .triggers
        .len();

    open_triggers_tab(&mut harness);
    let add_btn = harness
        .find_text("+ Add trigger")
        .expect("+ Add trigger button");
    harness.click_at(add_btn);
    harness.idle_frame();
    // A new trigger starts without an object: choose one.
    harness
        .editor
        .ui
        .trigger_form
        .as_mut()
        .expect("form")
        .event_object = "btn-start".into();

    {
        let form = harness
            .editor
            .ui
            .trigger_form
            .as_mut()
            .expect("trigger form open");
        form.action_tag = crate::triggers::ActionTag::PauseTimeline;
    }
    harness.idle_frame();

    // Default timeline target is "This slide" (None); open combo and select the layer.
    let timeline_combo = harness
        .find_text("This slide")
        .expect("timeline target combo");
    harness.click_at(timeline_combo);
    harness.idle_frame();

    let layer_choice = harness
        .find_text("Layer: Hint Layer")
        .expect("layer choice in timeline picker");
    harness.click_at(layer_choice);
    harness.idle_frame();

    let ok_btn = harness.find_text("Add").expect("primary button");
    harness.click_at(ok_btn);
    harness.idle_frame();
    assert!(harness.editor.ui.trigger_form.is_none());

    let saved = harness
        .editor
        .session
        .course
        .slide("s-intro")
        .expect("s-intro")
        .triggers[count_before]
        .clone();
    assert_eq!(
        saved.action,
        Action::PauseTimeline {
            timeline: Some(coursecraft_course::TimelineTarget::Layer(layer_id.clone())),
        }
    );

    // Reopen for edit and verify the layer target is preserved and displayed.
    harness.editor.ui.triggers.filter = "Hint Layer".to_owned();
    harness.idle_frame();
    let slide = harness
        .editor
        .session
        .course
        .slide("s-intro")
        .expect("s-intro")
        .clone();
    let saved_desc = describe(&saved, &slide);
    let row_pos = harness
        .find_trigger_row(&saved_desc)
        .expect("saved trigger row");
    harness.click_at(row_pos);
    harness.idle_frame();
    let edit_btn = harness
        .find_icon(coursecraft_render::Icon::PencilSimple)
        .expect("edit trigger button");
    harness.click_at(edit_btn);
    harness.idle_frame();

    let form = harness
        .editor
        .ui
        .trigger_form
        .as_ref()
        .expect("reopened form");
    assert_eq!(
        form.timeline_target,
        Some(coursecraft_course::TimelineTarget::Layer(layer_id))
    );
    assert!(harness.find_text("Layer: Hint Layer").is_some());
}

#[test]
fn m90_t4_trigger_dialog_close_button_and_conditions_work() {
    let mut harness = TestHarness::new_with_size(hello(), (1280.0, 800.0));
    harness.editor.selection.slide = "s-intro".into();
    let count_before = harness
        .editor
        .session
        .course
        .slide("s-intro")
        .expect("s-intro")
        .triggers
        .len();

    open_triggers_tab(&mut harness);
    let add_btn = harness
        .find_text("+ Add trigger")
        .expect("+ Add trigger button");
    harness.click_at(add_btn);
    harness.idle_frame();
    assert!(harness.editor.ui.trigger_form.is_some());

    // Title-bar close button closes without committing.
    let close_btn = harness
        .last_widgets
        .iter()
        .find(|n| n.label.as_deref() == Some("Close window"))
        .map(|n| n.bounds.center())
        .expect("title-bar close button");
    harness.click_at(close_btn);
    harness.idle_frame();
    assert!(
        harness.editor.ui.trigger_form.is_none(),
        "Close button should close the trigger dialog"
    );
    assert_eq!(
        harness
            .editor
            .session
            .course
            .slide("s-intro")
            .expect("s-intro")
            .triggers
            .len(),
        count_before
    );

    // Reopen, enable a condition, and save.
    let add_btn = harness
        .find_text("+ Add trigger")
        .expect("+ Add trigger button");
    harness.click_at(add_btn);
    harness.idle_frame();

    harness
        .editor
        .ui
        .trigger_form
        .as_mut()
        .expect("form")
        .event_object = "btn-start".into();
    let cond_checkbox = harness
        .find_text("Enable condition")
        .expect("Enable condition checkbox");
    harness.click_at(cond_checkbox);
    harness.idle_frame();
    assert!(
        harness
            .editor
            .ui
            .trigger_form
            .as_ref()
            .is_some_and(|f| f.condition_enabled),
        "Enable condition checkbox should enable conditions on the form"
    );
    {
        let form = harness
            .editor
            .ui
            .trigger_form
            .as_mut()
            .expect("trigger form open");
        form.condition_root = crate::triggers::ConditionNode::Compare {
            variable: "tabs_seen".to_owned(),
            op: coursecraft_course::CmpOp::Eq,
            value: coursecraft_course::ValueSource::Constant(coursecraft_course::Value::Number(
                0.0,
            )),
        };
    }
    harness.idle_frame();

    let ok_btn = harness.find_text("Add").expect("primary button");
    harness.click_at(ok_btn);
    harness.idle_frame();
    assert!(
        harness.editor.ui.trigger_form.is_none(),
        "Expected trigger dialog to close after OK; error={:?}",
        harness
            .editor
            .ui
            .trigger_form
            .as_ref()
            .and_then(|f| f.error_message.as_deref())
    );

    let triggers = &harness
        .editor
        .session
        .course
        .slide("s-intro")
        .expect("s-intro")
        .triggers;
    assert_eq!(triggers.len(), count_before + 1);
    assert!(triggers[count_before].condition.is_some());
}

#[test]
fn m90_t4_trigger_dialog_layer_pause_timeline_owner_and_slide_target() {
    let mut harness = TestHarness::new_with_size(hello(), (1280.0, 800.0));
    harness.editor.selection.slide = "s-intro".into();
    harness
        .editor
        .run(
            "layer.add",
            serde_json::json!({ "slide": "s-intro", "name": "Hint Layer" }),
        )
        .expect("add layer");
    let layer_id = harness
        .editor
        .session
        .course
        .slide("s-intro")
        .expect("s-intro")
        .layers
        .last()
        .expect("added layer")
        .id
        .clone();
    harness.editor.selection.layer = Some(layer_id.clone());

    open_triggers_tab(&mut harness);
    let add_btn = harness
        .find_text("+ Add trigger")
        .expect("+ Add trigger button");
    harness.click_at(add_btn);
    harness.idle_frame();
    // A new trigger starts without an object: choose one.
    harness
        .editor
        .ui
        .trigger_form
        .as_mut()
        .expect("form")
        .event_object = "btn-start".into();

    {
        let form = harness
            .editor
            .ui
            .trigger_form
            .as_mut()
            .expect("trigger form open");
        assert_eq!(form.owner_layer.as_deref(), Some(layer_id.as_str()));
        form.action_tag = crate::triggers::ActionTag::PauseTimeline;
    }
    harness.idle_frame();

    // On a layer trigger, `timeline: None` targets the layer (owner), not the base slide.
    let owner_combo = harness
        .find_text("This layer")
        .expect("layer timeline owner label");
    assert!(
        harness.find_text("This slide").is_none(),
        "layer trigger must not label timeline: None as 'This slide'"
    );

    harness.click_at(owner_combo);
    harness.idle_frame();
    let base_slide_choice = harness
        .find_text("Slide base timeline")
        .expect("Slide base timeline option");
    harness.click_at(base_slide_choice);
    harness.idle_frame();

    let ok_btn = harness.find_text("Add").expect("primary button");
    harness.click_at(ok_btn);
    harness.idle_frame();
    assert!(harness.editor.ui.trigger_form.is_none());

    let layer = harness
        .editor
        .session
        .course
        .slide("s-intro")
        .expect("s-intro")
        .layer(&layer_id)
        .expect("Hint Layer");
    assert_eq!(layer.triggers.len(), 1);
    assert_eq!(
        layer.triggers[0].action,
        Action::PauseTimeline {
            timeline: Some(coursecraft_course::TimelineTarget::Slide),
        }
    );
}

#[test]
fn m90_t4_trigger_dialog_pseudo_locale_localizes_dialog_and_background_audio() {
    let mut course = hello();
    course.background_audio = Some(coursecraft_course::BackgroundAudio {
        src: "theme.mp3".to_owned(),
        volume: 0.5,
        looping: true,
        duck_to: None,
    });
    let mut harness = TestHarness::new_with_size(course, (1280.0, 800.0));
    harness.editor.selection.slide = "s-intro".into();
    harness.editor.set_language("pseudo");

    open_triggers_tab(&mut harness);
    let add_btn = harness
        .find_text("⟦+ Add trigger⟧")
        .expect("pseudo + Add trigger button");
    harness.click_at(add_btn);
    harness.idle_frame();

    {
        let form = harness
            .editor
            .ui
            .trigger_form
            .as_mut()
            .expect("trigger form open");
        form.action_tag = crate::triggers::ActionTag::PlayMedia;
        form.media_object = coursecraft_course::BACKGROUND_AUDIO_ID.to_owned();
        form.event_tag = crate::triggers::EventKindTag::MediaEnds;
        form.event_object = coursecraft_course::BACKGROUND_AUDIO_ID.to_owned();
    }
    harness.idle_frame();

    for text in [
        "New trigger",
        "Trigger summary",
        "Event",
        "When",
        "Condition",
        "Enable condition",
        "Background audio",
    ] {
        assert!(
            harness.find_text(&format!("⟦{text}⟧")).is_some(),
            "{text:?} is not drawn through tl! in Trigger dialog"
        );
        assert!(
            harness.find_text(text).is_none(),
            "{text:?} is drawn without tl! in Trigger dialog"
        );
    }
    assert!(
        harness.find_texts("⟦Background audio⟧").len() >= 2,
        "both PlayMedia and MediaEnds combo headers should localize Background audio"
    );
}
