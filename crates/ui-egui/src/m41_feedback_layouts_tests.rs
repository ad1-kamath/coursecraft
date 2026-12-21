//! M41 task 9: the Feedback Layouts view. Entering and leaving it, the three ribbon buttons,
//! the contextual tab, reset, and apply asking first.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::ribbon::spec::{self, Action, UiAction};
use crate::test_harness::TestHarness;
use coursecraft_course::{FEEDBACK_LAYOUTS_ID, FeedbackKind};
use coursecraft_engine::Session;
use serde_json::json;

fn harness() -> TestHarness {
    let mut s = Session::blank("Feedback");
    s.execute(
        "question.insert",
        &json!({ "slide": "slide1", "kind": "multiple_choice" }),
    )
    .expect("question");
    let mut h = TestHarness::new_with_size(s.course.clone(), (1600.0, 1000.0));
    h.editor.ui.ribbon.visible = true;
    h.idle_frame();
    h
}

fn dispatch(h: &mut TestHarness, action: UiAction) {
    let mut requests = Vec::new();
    crate::ribbon::dispatch_action(&mut h.editor, Action::Ui(action), &h.ctx, &mut requests);
    h.idle_frame();
}

fn texts(h: &TestHarness, kind: FeedbackKind) -> Vec<String> {
    h.editor
        .session
        .course
        .feedback_layout(kind)
        .map(|layer| {
            layer
                .objects
                .iter()
                .filter_map(|o| match &o.kind {
                    coursecraft_course::ObjectKind::Text { text, .. } => Some(text.clone()),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn the_three_buttons_open_the_view_and_are_no_longer_drawn_disabled() {
    for id in [
        "slides.feedback_layouts",
        "view.feedback_layouts",
        "question_design.feedback_layouts",
    ] {
        let item = spec::all_items().find(|i| i.id == id).expect(id);
        assert_eq!(item.action, Action::Ui(UiAction::FeedbackLayouts), "{id}");
    }
}

#[test]
fn entering_makes_the_layouts_selects_correct_and_hides_the_question_panel() {
    let mut h = harness();
    assert!(h.editor.session.course.feedback_layouts.is_none());
    dispatch(&mut h, UiAction::FeedbackLayouts);
    assert!(h.editor.is_feedback_layouts_view());
    assert!(h.editor.is_master_view(), "it is a Master View mode");
    assert_eq!(h.editor.selection.slide, FEEDBACK_LAYOUTS_ID);
    assert_eq!(h.editor.selection.layer.as_deref(), Some("correct"));
    assert_eq!(
        h.editor.current_feedback_kind(),
        Some(FeedbackKind::Correct)
    );
    assert!(h.editor.session.course.feedback_layouts.is_some());
    assert_eq!(h.editor.ui.ribbon.tab, spec::FEEDBACK_TAB.id);
    assert!(
        crate::timeline::bottom_tab_unavailable(&h.editor, crate::BottomTab::Question).is_some()
    );
}

#[test]
fn the_left_panel_picks_a_layout_and_edits_reach_that_layer() {
    let mut h = harness();
    dispatch(&mut h, UiAction::FeedbackLayouts);
    h.editor.select_feedback_layout(FeedbackKind::TryAgain);
    h.idle_frame();
    assert_eq!(h.editor.selection.layer.as_deref(), Some("try_again"));
    let r = h
        .editor
        .run(
            "object.add",
            json!({
                "slide": h.editor.selection.slide,
                "layer": h.editor.selection.layer,
                "kind": { "type": "text", "text": "Extra" },
                "frame": { "x": 10, "y": 10, "w": 200, "h": 40 }
            }),
        )
        .expect("object added to the layout");
    assert!(r.get("id").is_some());
    assert!(texts(&h, FeedbackKind::TryAgain).contains(&"Extra".to_owned()));
    assert!(!texts(&h, FeedbackKind::Correct).contains(&"Extra".to_owned()));
}

#[test]
fn closing_goes_back_to_the_slide_and_the_masters_button_switches_modes() {
    let mut h = harness();
    dispatch(&mut h, UiAction::FeedbackLayouts);
    dispatch(&mut h, UiAction::CloseFeedbackLayouts);
    assert!(!h.editor.is_feedback_layouts_view());
    assert!(!h.editor.is_master_view());
    assert_eq!(h.editor.selection.slide, "slide1");
    assert_ne!(h.editor.ui.ribbon.tab, spec::FEEDBACK_TAB.id);

    dispatch(&mut h, UiAction::FeedbackLayouts);
    dispatch(&mut h, UiAction::SlideMaster);
    assert!(h.editor.is_master_view());
    assert!(!h.editor.is_feedback_layouts_view());
    assert_eq!(h.editor.ui.ribbon.tab, spec::MASTER_TAB.id);
    dispatch(&mut h, UiAction::SlideView);
    assert!(!h.editor.is_master_view());
}

#[test]
fn undoing_the_creation_leaves_the_view() {
    let mut h = harness();
    dispatch(&mut h, UiAction::FeedbackLayouts);
    h.editor.run("edit.undo", json!({})).expect("undo");
    h.idle_frame();
    assert!(h.editor.session.course.feedback_layouts.is_none());
    assert!(!h.editor.is_feedback_layouts_view());
    assert!(!h.editor.is_master_view());
}

#[test]
fn reset_layout_restores_the_default_and_needs_a_selected_layout() {
    let mut h = harness();
    assert!(crate::ribbon::ui_available(&h.editor, UiAction::ResetFeedbackLayout).is_err());
    dispatch(&mut h, UiAction::FeedbackLayouts);
    assert!(crate::ribbon::ui_available(&h.editor, UiAction::ResetFeedbackLayout).is_ok());
    let object = h
        .editor
        .session
        .course
        .feedback_layout(FeedbackKind::Correct)
        .and_then(|l| {
            l.objects
                .iter()
                .find(|o| Some(&o.id) == l.dialog_description.as_ref())
        })
        .map(|o| o.id.clone())
        .expect("object");
    h.editor
        .run(
            "text.set",
            json!({ "slide": FEEDBACK_LAYOUTS_ID, "layer": "correct", "object": object, "text": "Mine" }),
        )
        .expect("edit");
    assert_eq!(texts(&h, FeedbackKind::Correct), ["Correct!", "Mine"]);
    dispatch(&mut h, UiAction::ResetFeedbackLayout);
    assert_eq!(
        texts(&h, FeedbackKind::Correct),
        ["Correct!", "That's the right answer."]
    );
}

#[test]
fn apply_asks_first_with_the_count_and_changes_nothing_until_confirmed() {
    let mut h = harness();
    dispatch(&mut h, UiAction::FeedbackLayouts);
    let object = h
        .editor
        .session
        .course
        .feedback_layout(FeedbackKind::Correct)
        .and_then(|l| {
            l.objects
                .iter()
                .find(|o| Some(&o.id) == l.dialog_description.as_ref())
        })
        .map(|o| o.id.clone())
        .expect("object");
    h.editor
        .run(
            "text.set",
            json!({ "slide": FEEDBACK_LAYOUTS_ID, "layer": "correct", "object": object, "text": "Applied!" }),
        )
        .expect("edit");
    let before = h.editor.session.course.clone();
    assert_eq!(h.editor.feedback_apply_count(FeedbackKind::Correct), 1);
    dispatch(&mut h, UiAction::ApplyFeedbackLayout);
    assert_eq!(
        h.editor.ui.pending_apply_feedback,
        Some(FeedbackKind::Correct)
    );
    h.idle_frame();
    assert!(h.find_text("Apply to existing questions").is_some());
    assert!(
        h.find_text_containing("Replace 1 existing Correct layer(s)")
            .is_some(),
        "the dialog body shows the count and kind"
    );
    assert_eq!(h.editor.session.course, before, "asking changes nothing");
    // Cancel in the dialog: nothing changes and the dialog closes.
    let cancel = *h.find_texts("Cancel").last().expect("Cancel button");
    h.click_at(cancel);
    h.idle_frame();
    assert_eq!(h.editor.ui.pending_apply_feedback, None);
    assert_eq!(
        h.editor.session.course, before,
        "cancelling changes nothing"
    );

    // Ask again and confirm in the dialog this time.
    dispatch(&mut h, UiAction::ApplyFeedbackLayout);
    h.idle_frame();
    let confirm = *h
        .find_texts("Apply to existing questions")
        .last()
        .expect("confirm button");
    h.click_at(confirm);
    h.idle_frame();
    assert_eq!(h.editor.ui.pending_apply_feedback, None);
    let slide = h.editor.session.course.slide("slide1").expect("slide");
    let correct = slide
        .layers
        .iter()
        .find(|l| l.name == "Correct")
        .expect("layer");
    assert!(
        correct
            .objects
            .iter()
            .any(|o| matches!(&o.kind, coursecraft_course::ObjectKind::Text { text, .. } if text == "Applied!"))
    );
}

#[test]
fn a_deleted_layout_stays_chosen_and_reset_restores_it() {
    let mut h = harness();
    dispatch(&mut h, UiAction::FeedbackLayouts);
    h.editor
        .run(
            "layer.delete",
            json!({ "slide": FEEDBACK_LAYOUTS_ID, "layer": "incorrect" }),
        )
        .expect("delete the incorrect layout");
    h.editor.select_feedback_layout(FeedbackKind::Incorrect);
    h.idle_frame();
    assert_eq!(
        h.editor.current_feedback_kind(),
        Some(FeedbackKind::Incorrect)
    );
    assert!(
        crate::ribbon::ui_available(&h.editor, UiAction::ResetFeedbackLayout).is_ok(),
        "Reset stays available for a deleted layout"
    );
    assert_eq!(
        crate::ribbon::ui_available(&h.editor, UiAction::ApplyFeedbackLayout),
        Err("Reset this layout first")
    );
    dispatch(&mut h, UiAction::ResetFeedbackLayout);
    assert!(
        h.editor
            .session
            .course
            .feedback_layout(FeedbackKind::Incorrect)
            .is_some()
    );
}

#[test]
fn switching_modes_from_view_follows_to_the_modes_tab() {
    let mut h = harness();
    dispatch(&mut h, UiAction::FeedbackLayouts);
    assert_eq!(h.editor.ui.ribbon.tab, spec::FEEDBACK_TAB.id);
    // From Feedback Layouts, the View tab's Slide Master button switches mode.
    h.editor.ui.ribbon.tab = "view";
    dispatch(&mut h, UiAction::SlideMaster);
    assert!(h.editor.is_master_view());
    assert!(!h.editor.is_feedback_layouts_view());
    assert_eq!(h.editor.ui.ribbon.tab, spec::MASTER_TAB.id);
    // And back the same way.
    h.editor.ui.ribbon.tab = "view";
    dispatch(&mut h, UiAction::FeedbackLayouts);
    assert!(h.editor.is_feedback_layouts_view());
    assert_eq!(h.editor.ui.ribbon.tab, spec::FEEDBACK_TAB.id);
}

#[test]
fn creating_a_master_leaves_feedback_layouts() {
    let mut h = harness();
    dispatch(&mut h, UiAction::FeedbackLayouts);
    h.editor.create_master();
    h.idle_frame();
    assert!(!h.editor.is_feedback_layouts_view());
    assert_ne!(h.editor.selection.slide, FEEDBACK_LAYOUTS_ID);
}

#[test]
fn the_slide_inspector_hides_slide_settings_in_feedback_layouts() {
    let mut h = harness();
    dispatch(&mut h, UiAction::FeedbackLayouts);
    h.editor.ui.properties_tab = crate::PropertiesTab::Slide;
    h.idle_frame();
    h.idle_frame();
    for hidden in [
        "Hide slide from navigation",
        "Next unlocks",
        "Player on this slide",
        "Create a master",
        "Swipe Previous",
        "When revisiting",
    ] {
        assert!(
            h.find_text_containing(hidden).is_none(),
            "{hidden:?} must not show for the feedback layouts slide"
        );
    }
    assert!(
        h.find_text_containing("Feedback layouts have no slide settings")
            .is_some(),
        "a caption explains what is hidden"
    );
}
