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
    // The first text object is preselected as the prompt object.
    assert_eq!(st.prompt_object.as_deref(), Some(a.as_str()));
    for kind in [ConvertKind::PickOne, ConvertKind::PickMany] {
        st.kind = kind;
        assert!(st.request(&slide).is_err());
    }
    st.answers.extend([a.clone(), b.clone()]);
    st.correct.extend([a.clone(), b.clone()]);
    st.kind = ConvertKind::PickOne;
    assert!(st.request(&slide).is_err(), "two correct answers");
    // The prompt object cannot also be an answer.
    assert!(
        st.request(&slide).is_err(),
        "prompt object reused as an answer"
    );
    st.kind = ConvertKind::PickMany;
    assert!(
        st.request(&slide).is_err(),
        "prompt object reused as an answer"
    );
    st.prompt_object = None;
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

fn add_image(s: &mut coursecraft_engine::Session, id: Option<&str>, drag: bool) -> String {
    let mut p = json!({
        "slide": "slide1",
        "kind": { "type": "image", "src": "map.png" },
        "frame": { "x": 400, "y": 100, "w": 200, "h": 100 }
    });
    if let Some(id) = id {
        p["id"] = json!(id);
    }
    let made = s.execute("object.add", &p).expect("image");
    let image = made["id"].as_str().unwrap().to_owned();
    if drag {
        s.execute(
            "object.set_drag",
            &json!({ "slide": "slide1", "object": image, "drag": { "targets": [] } }),
        )
        .expect("drag");
    }
    image
}

fn add_text_entry(s: &mut coursecraft_engine::Session) -> String {
    s.execute("variable.add", &json!({ "name": "ans", "value": "" }))
        .expect("variable");
    s.execute(
        "object.add",
        &json!({ "slide": "slide1", "kind": { "type": "text_entry", "variable": "ans" },
            "frame": { "x": 100, "y": 400, "w": 300, "h": 50 } }),
    )
    .expect("text entry")["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn a_draggable_or_grouped_picture_is_never_preselected_or_accepted() {
    // Only picture is draggable.
    let mut s = coursecraft_engine::Session::blank("Convert");
    let pic = add_image(&mut s, None, true);
    let slide = s.course.slide("slide1").unwrap().clone();
    let mut st = ConvertDialogState::new(&slide);
    st.kind = ConvertKind::Hotspot;
    assert_eq!(st.picture, None, "a draggable picture is not preselected");
    st.picture = Some(pic.clone());
    assert!(st.request(&slide).is_err());
    let _ = pic;

    // Only picture sits in an interactive group.
    let mut s = coursecraft_engine::Session::blank("Convert");
    let pic = add_image(&mut s, None, false);
    let other = {
        let made = s
            .execute(
                "object.add",
                &json!({ "slide": "slide1", "kind": { "type": "text", "text": "Lbl" },
                    "frame": { "x": 100, "y": 300, "w": 200, "h": 50 } }),
            )
            .expect("text");
        made["id"].as_str().unwrap().to_owned()
    };
    let gid = s
        .execute(
            "object.group",
            &json!({ "slide": "slide1", "objects": [pic.clone(), other] }),
        )
        .expect("group")["group"]
        .as_str()
        .unwrap()
        .to_owned();
    s.execute(
        "group.set_interactive",
        &json!({ "slide": "slide1", "group": gid, "interactive": true }),
    )
    .expect("interactive");
    let slide = s.course.slide("slide1").unwrap().clone();
    let mut st = ConvertDialogState::new(&slide);
    st.kind = ConvertKind::Hotspot;
    assert_eq!(st.picture, None, "a grouped picture is not preselected");
    st.picture = Some(pic);
    assert!(st.request(&slide).is_err());
}

#[test]
fn a_drag_item_cannot_also_be_a_drop_target() {
    let (h, a, b) = harness();
    let slide = h.editor.session.course.slide("slide1").unwrap().clone();
    let mut st = ConvertDialogState::new(&slide);
    st.prompt_object = None;
    st.kind = ConvertKind::DragDrop;
    st.drag.insert(a.clone(), Some(b.clone()));
    st.drag.insert(b.clone(), Some(a.clone()));
    assert!(
        st.request(&slide).is_err(),
        "both objects are items and targets"
    );
}

#[test]
fn a_failed_conversion_keeps_the_dialog_open() {
    let (mut h, _, _) = harness();
    dispatch(&mut h, UiAction::ConvertToQuestion);
    let input = {
        let session = &mut h.editor.session;
        add_text_entry(session)
    };
    let state = h.editor.ui.convert_dialog.as_mut().expect("dialog open");
    state.kind = ConvertKind::TextEntry;
    state.input = Some(input.clone());
    state.accepted = "Paris".to_owned();
    // The entry itself is deleted, so the engine refuses the conversion.
    h.editor
        .run(
            "object.delete",
            json!({ "slide": "slide1", "object": input.clone() }),
        )
        .expect("delete the entry");
    h.idle_frame();
    let convert = *h.find_texts("Convert").last().expect("Convert button");
    h.click_at(convert);
    h.idle_frame();
    assert!(
        h.editor.ui.convert_dialog.is_some(),
        "a failed conversion keeps the dialog and its picks"
    );
}

#[test]
fn converting_reopens_a_closed_question_panel() {
    let (mut h, a, b) = harness();
    h.editor.ui.dock.enabled = true;
    // The Question panel is closed and was the last bottom tab shown.
    h.editor.ui.bottom_tab = crate::BottomTab::Question;
    h.editor.ui.dock.shown_bottom = crate::BottomTab::Question;
    crate::dock::set_open(&mut h.editor, crate::dock::Panel::Question, false);
    assert!(!crate::dock::is_open(
        &h.editor,
        crate::dock::Panel::Question
    ));
    dispatch(&mut h, UiAction::ConvertToQuestion);
    let state = h.editor.ui.convert_dialog.as_mut().expect("dialog open");
    state.prompt_object = None;
    state.answers.extend([a, b.clone()]);
    state.correct.insert(b);
    h.idle_frame();
    let convert = *h.find_texts("Convert").last().expect("Convert button");
    h.click_at(convert);
    h.idle_frame();
    h.idle_frame();
    assert!(h.editor.ui.convert_dialog.is_none());
    assert_eq!(h.editor.ui.bottom_tab, crate::BottomTab::Question);
    assert!(
        crate::dock::is_open(&h.editor, crate::dock::Panel::Question),
        "the Question panel reopens"
    );
}
