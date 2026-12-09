//! M41 task 10: Insert › Slide › Convert to Custom Question. The ribbon control's states and
//! the dialog flow.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::convert_question::{ConvertDialogState, ConvertKind};
use crate::ribbon::spec::{self, Action, UiAction};
use crate::test_harness::TestHarness;
use coursecraft_engine::Session;
use serde_json::json;

fn harness() -> (TestHarness, String, String) {
    let mut s = Session::blank("Convert");
    let mut add = |label: &str, y: i32| {
        s.execute(
            "object.add",
            &json!({ "slide": "slide1", "kind": { "type": "text", "text": label },
                "frame": { "x": 100, "y": y, "w": 300, "h": 60 } }),
        )
        .expect("add")["id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let a = add("Paris", 100);
    let b = add("Rome", 200);
    let mut h = TestHarness::new_with_size(s.course.clone(), (1600.0, 1000.0));
    h.editor.ui.ribbon.visible = true;
    h.idle_frame();
    (h, a, b)
}

fn dispatch(h: &mut TestHarness, action: UiAction) {
    let mut requests = Vec::new();
    crate::ribbon::dispatch_action(&mut h.editor, Action::Ui(action), &h.ctx, &mut requests);
    h.idle_frame();
}

fn available(h: &TestHarness) -> Result<(), &'static str> {
    crate::ribbon::ui_available(&h.editor, UiAction::ConvertToQuestion)
}

#[test]
fn the_control_is_wired_and_no_longer_drawn_disabled_for_the_reason_of_missing_work() {
    let item = spec::all_items()
        .find(|i| i.id == "insert.convert_question")
        .expect("item");
    assert_eq!(item.action, Action::Ui(UiAction::ConvertToQuestion));
}

#[test]
fn enabled_on_a_normal_slide_and_disabled_with_a_reason_otherwise() {
    let (mut h, _, _) = harness();
    assert_eq!(available(&h), Ok(()));
    h.editor
        .run("question.insert", json!({ "slide": "slide1" }))
        .expect("question");
    assert_eq!(available(&h), Err("This slide already has a question"));
    h.editor.run("edit.undo", json!({})).expect("undo");
    assert_eq!(available(&h), Ok(()));
    h.editor.ui.master_view = true;
    assert_eq!(available(&h), Err(crate::ribbon::MASTER));
    h.editor.ui.master_view = false;
    h.editor.selection.slide = "nowhere".into();
    assert!(available(&h).is_err());
}

#[test]
fn the_dialog_converts_in_one_undo_step_and_opens_the_question_panel() {
    let (mut h, a, b) = harness();
    let before = h.editor.session.course.clone();
    dispatch(&mut h, UiAction::ConvertToQuestion);
    let state = h.editor.ui.convert_dialog.as_mut().expect("dialog open");
    assert_eq!(state.kind, ConvertKind::PickOne);
    // The first text object asks the question; the answers are not picked yet.
    assert_eq!(state.prompt_object.as_deref(), Some(a.as_str()));
    state.prompt_object = None;
    h.idle_frame();
    // Not ready: the Convert button is disabled and nothing changes.
    assert!(!h.find_texts("Convert").is_empty());
    assert!(
        h.editor
            .session
            .course
            .slides()
            .all(|s| s.question.is_none())
    );

    let state = h.editor.ui.convert_dialog.as_mut().unwrap();
    state.answers.extend([a.clone(), b.clone()]);
    state.correct.insert(b.clone());
    let preview = {
        let slide = h.editor.session.course.slide("slide1").unwrap();
        h.editor.ui.convert_dialog.as_ref().unwrap().preview(slide)
    };
    assert!(preview.iter().any(|l| l.contains("Rome") || l.contains(&b)));
    h.idle_frame();
    let convert = *h.find_texts("Convert").last().expect("Convert button");
    h.click_at(convert);
    h.idle_frame();
    assert!(h.editor.ui.convert_dialog.is_none(), "the dialog closes");
    let q = h
        .editor
        .session
        .course
        .slide("slide1")
        .unwrap()
        .question
        .clone()
        .expect("converted");
    assert_eq!(q.choices.len(), 2);
    assert!(q.choices[1].correct);
    assert_eq!(h.editor.ui.bottom_tab, crate::BottomTab::Question);
    assert_eq!(available(&h), Err("This slide already has a question"));
    h.editor.run("edit.undo", json!({})).expect("undo");
    assert_eq!(h.editor.session.course, before);
}

#[test]
fn the_picks_become_command_parameters_for_every_type() {
    let (h, a, b) = harness();
    let slide = h.editor.session.course.slide("slide1").unwrap().clone();
    let mut st = ConvertDialogState::new(&slide);
    for kind in [ConvertKind::PickOne, ConvertKind::PickMany] {
        st.kind = kind;
        assert!(st.request(&slide).is_err());
    }
    st.answers.extend([a.clone(), b.clone()]);
    st.correct.extend([a.clone(), b.clone()]);
    st.kind = ConvertKind::PickOne;
    assert!(st.request(&slide).is_err(), "two correct answers");
    st.kind = ConvertKind::PickMany;
    let p = st.request(&slide).expect("ready");
    assert_eq!(p["type"], "pick_many");
    st.kind = ConvertKind::DragDrop;
    assert!(st.request(&slide).is_err());
    st.drag.insert(a.clone(), Some(b.clone()));
    assert_eq!(st.request(&slide).unwrap()["items"][0]["target"], json!(b));
    st.kind = ConvertKind::Hotspot;
    assert!(st.request(&slide).is_err(), "no picture on this slide");
    st.kind = ConvertKind::TextEntry;
    assert!(st.request(&slide).is_err());
    st.kind = ConvertKind::Custom;
    assert_eq!(st.request(&slide).unwrap()["type"], "custom");
}
