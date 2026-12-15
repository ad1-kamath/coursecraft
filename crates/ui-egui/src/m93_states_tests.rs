//! M93 T1 tests: preserving state text formatting across inline edit, inspector, and toolbar.

use crate::test_harness::TestHarness;
use crate::text_format::{self, Change};
use crate::ui_state::StateEditSession;
use coursecraft_course::{Course, ObjectKind, StateDef};

fn course_for_t1() -> Course {
    Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "c-m93-t1",
            "title": "M93 T1",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "objects": [
                        {
                            "id": "txt-whole",
                            "frame": { "x": 40.0, "y": 40.0, "w": 300.0, "h": 80.0 },
                            "kind": {
                                "type": "text",
                                "text": "Hello",
                                "style": { "font": "Inter", "size": 24.0, "color": "#111111" },
                                "runs": [{ "text": "Hello", "bold": true, "italic": true }]
                            },
                            "states": [{ "name": "hover", "text": "Legacy" }]
                        },
                        {
                            "id": "txt-partial",
                            "frame": { "x": 40.0, "y": 140.0, "w": 300.0, "h": 80.0 },
                            "kind": {
                                "type": "text",
                                "text": "Hi bold",
                                "style": { "font": "Inter", "size": 24.0, "color": "#111111" },
                                "runs": [
                                    { "text": "Hi " },
                                    { "text": "bold", "bold": true }
                                ]
                            },
                            "states": [{ "name": "hover" }]
                        },
                        {
                            "id": "shp-bold",
                            "frame": { "x": 40.0, "y": 240.0, "w": 240.0, "h": 100.0 },
                            "kind": {
                                "type": "shape",
                                "shape": "rectangle",
                                "fill": "#EEEEEE",
                                "text": {
                                    "text": "Shape",
                                    "style": { "font": "Inter", "size": 20.0, "color": "#111111" },
                                    "runs": [{ "text": "Shape", "bold": true, "underline": true }]
                                }
                            },
                            "states": [{ "name": "selected", "text": "OldShape" }]
                        },
                        {
                            "id": "btn-bold",
                            "frame": { "x": 40.0, "y": 360.0, "w": 220.0, "h": 60.0 },
                            "kind": {
                                "type": "button",
                                "label": "Click here",
                                "fill": "#1166CC",
                                "style": { "font": "Inter", "size": 18.0, "bold": true, "color": "#FFFFFF" }
                            },
                            "states": [{
                                "name": "hover",
                                "text": "Click here",
                                "runs": [
                                    { "text": "Click ", "bold": false },
                                    { "text": "here", "bold": true }
                                ]
                            }]
                        },
                        {
                            "id": "txt-diff",
                            "frame": { "x": 400.0, "y": 40.0, "w": 300.0, "h": 80.0 },
                            "kind": {
                                "type": "text",
                                "text": "NormalBold",
                                "style": { "font": "Inter", "size": 20.0, "bold": true, "color": "#111111" },
                                "runs": [{ "text": "NormalBold", "bold": true }]
                            },
                            "states": [{
                                "name": "hover",
                                "text": "HoverPlain",
                                "runs": [{ "text": "HoverPlain", "bold": false }]
                            }]
                        },
                        {
                            "id": "txt-diff-rev",
                            "frame": { "x": 400.0, "y": 140.0, "w": 300.0, "h": 80.0 },
                            "kind": {
                                "type": "text",
                                "text": "NormalPlain",
                                "style": { "font": "Inter", "size": 20.0, "bold": false, "color": "#111111" },
                                "runs": [{ "text": "NormalPlain", "bold": false }]
                            },
                            "states": [{
                                "name": "hover",
                                "text": "HoverBold",
                                "runs": [{ "text": "HoverBold", "bold": true }]
                            }]
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course")
}

fn state_of<'a>(h: &'a TestHarness, obj_id: &str, name: &str) -> &'a StateDef {
    h.editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object(obj_id)
        .unwrap()
        .0
        .states
        .iter()
        .find(|s| s.name == name)
        .expect("state exists")
}

fn enter_state(h: &mut TestHarness, obj_id: &str, state_name: &str) {
    h.editor.selection.set_many([obj_id.to_owned()]);
    h.editor.ui.editing_state = Some(StateEditSession {
        slide_id: "s1".into(),
        object_id: obj_id.into(),
        state_name: state_name.into(),
        selected_extra: None,
    });
    h.idle_frame();
}

#[test]
fn m93_t1_inline_edit_text_state_keeps_whole_and_partial_bold() {
    let mut h = TestHarness::new(course_for_t1());

    // 1) Legacy state with `state.text` and no `state.runs` inherits Normal's bold+italic,
    //    even after select-all + delete to empty + retype.
    enter_state(&mut h, "txt-whole", "hover");
    crate::canvas::start_inline_edit(&mut h.editor, "txt-whole");
    let (edit_snap, style_snap) = {
        let edit = h.editor.ui.inline_edit.as_ref().expect("inline edit");
        assert_eq!(edit.buffer, "Legacy");
        assert_eq!(edit.live_runs.len(), 1);
        assert_eq!(edit.live_runs[0].bold, Some(true));
        assert_eq!(edit.live_runs[0].italic, Some(true));
        assert!(matches!(
            &h.editor
                .session
                .course
                .slide("s1")
                .unwrap()
                .object("txt-whole")
                .unwrap()
                .0
                .kind,
            ObjectKind::Text { .. }
        ));
        let ObjectKind::Text { style, .. } = &h
            .editor
            .session
            .course
            .slide("s1")
            .unwrap()
            .object("txt-whole")
            .unwrap()
            .0
            .kind
        else {
            return;
        };
        (edit.clone(), style.clone())
    };
    crate::canvas::update_inline_edit_buffer(&mut h.editor, &edit_snap, &style_snap, "");
    let edit_empty = h.editor.ui.inline_edit.as_ref().unwrap().clone();
    crate::canvas::update_inline_edit_buffer(&mut h.editor, &edit_empty, &style_snap, "Updated");
    crate::canvas::commit_inline_edit(&mut h.editor);
    h.idle_frame();

    let st = state_of(&h, "txt-whole", "hover");
    assert_eq!(st.text.as_deref(), Some("Updated"));
    let runs = st.runs.as_ref().expect("state runs saved");
    assert_eq!(runs[0].text, "Updated");
    assert_eq!(runs[0].bold, Some(true));
    assert_eq!(runs[0].italic, Some(true));
    // Normal unchanged.
    assert!(matches!(
        &h.editor
            .session
            .course
            .slide("s1")
            .unwrap()
            .object("txt-whole")
            .unwrap()
            .0
            .kind,
        ObjectKind::Text { text, .. } if text == "Hello"
    ));

    // 2) Partial bold ("Hi **bold**" -> "Hi **bold!**") preserves non-bold + bold runs.
    enter_state(&mut h, "txt-partial", "hover");
    crate::canvas::start_inline_edit(&mut h.editor, "txt-partial");
    if let Some(edit) = h.editor.ui.inline_edit.as_mut() {
        edit.buffer = "Hi bold!".to_owned();
    }
    crate::canvas::commit_inline_edit(&mut h.editor);
    h.idle_frame();

    let st2 = state_of(&h, "txt-partial", "hover");
    let runs2 = st2.runs.as_ref().expect("partial runs saved");
    assert_eq!(runs2.len(), 2);
    assert_eq!(runs2[0].text, "Hi ");
    assert_ne!(runs2[0].bold, Some(true));
    assert_eq!(runs2[1].text, "bold!");
    assert_eq!(runs2[1].bold, Some(true));
}

#[test]
fn m93_t1_inline_edit_shape_state_keeps_bold() {
    let mut h = TestHarness::new(course_for_t1());
    enter_state(&mut h, "shp-bold", "selected");
    crate::canvas::start_inline_edit(&mut h.editor, "shp-bold");
    let (edit_snap, style_snap) = {
        let edit = h.editor.ui.inline_edit.as_ref().expect("inline edit");
        assert_eq!(edit.buffer, "OldShape");
        assert_eq!(edit.live_runs.len(), 1);
        assert_eq!(edit.live_runs[0].bold, Some(true));
        assert_eq!(edit.live_runs[0].underline, Some(true));
        assert!(matches!(
            &h.editor
                .session
                .course
                .slide("s1")
                .unwrap()
                .object("shp-bold")
                .unwrap()
                .0
                .kind,
            ObjectKind::Shape { text: Some(_), .. }
        ));
        let ObjectKind::Shape { text: Some(t), .. } = &h
            .editor
            .session
            .course
            .slide("s1")
            .unwrap()
            .object("shp-bold")
            .unwrap()
            .0
            .kind
        else {
            return;
        };
        (edit.clone(), t.style.clone())
    };
    crate::canvas::update_inline_edit_buffer(&mut h.editor, &edit_snap, &style_snap, "");
    let edit_empty = h.editor.ui.inline_edit.as_ref().unwrap().clone();
    crate::canvas::update_inline_edit_buffer(&mut h.editor, &edit_empty, &style_snap, "NewShape");
    crate::canvas::commit_inline_edit(&mut h.editor);
    h.idle_frame();

    let st = state_of(&h, "shp-bold", "selected");
    let runs = st.runs.as_ref().expect("shape state runs saved");
    assert_eq!(runs[0].text, "NewShape");
    assert_eq!(runs[0].bold, Some(true));
    assert_eq!(runs[0].underline, Some(true));
}

#[test]
fn m93_t1_inline_edit_button_state_keeps_bold() {
    let mut h = TestHarness::new(course_for_t1());
    enter_state(&mut h, "btn-bold", "hover");
    crate::canvas::start_inline_edit(&mut h.editor, "btn-bold");
    if let Some(edit) = h.editor.ui.inline_edit.as_mut() {
        assert_eq!(edit.buffer, "Click here");
        assert_eq!(edit.live_runs.len(), 2);
        edit.buffer = "Click here!".to_owned();
    }
    crate::canvas::commit_inline_edit(&mut h.editor);
    h.idle_frame();

    let st = state_of(&h, "btn-bold", "hover");
    let runs = st.runs.as_ref().expect("button state runs saved");
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0].text, "Click ");
    assert_eq!(runs[0].bold, Some(false));
    assert_eq!(runs[1].text, "here!");
    assert_eq!(runs[1].bold, Some(true));
    assert!(matches!(
        &h.editor
            .session
            .course
            .slide("s1")
            .unwrap()
            .object("btn-bold")
            .unwrap()
            .0
            .kind,
        ObjectKind::Button { label, .. } if label == "Click here"
    ));
}

#[test]
fn m93_t1_toolbar_and_text_panel_show_state_formatting() {
    let mut h = TestHarness::new(course_for_t1());
    h.editor.ui.ribbon.visible = true;

    // Normal is bold, hover is NOT bold.
    enter_state(&mut h, "txt-diff", "hover");
    let state = text_format::state(&h.editor).expect("text_format state in Edit-State Mode");
    assert_eq!(state.bold, Some(false));
    assert_eq!(
        h.editor.ui.ribbon.text.as_ref().ok().and_then(|s| s.bold),
        Some(false)
    );

    // Toggling Bold in toolbar mutates only the hover state, not Normal.
    assert!(text_format::apply(&mut h.editor, &Change::Bold));
    h.idle_frame();
    assert_eq!(
        text_format::state(&h.editor).and_then(|s| s.bold),
        Some(true)
    );
    assert_eq!(
        h.editor.ui.ribbon.text.as_ref().ok().and_then(|s| s.bold),
        Some(true)
    );
    let hover = state_of(&h, "txt-diff", "hover");
    assert_ne!(
        hover
            .runs
            .as_ref()
            .and_then(|r| r.first())
            .and_then(|r| r.bold),
        Some(false)
    );
    assert!(matches!(
        &h.editor
            .session
            .course
            .slide("s1")
            .unwrap()
            .object("txt-diff")
            .unwrap()
            .0
            .kind,
        ObjectKind::Text { runs, .. } if runs[0].bold == Some(true)
    ));

    // Normal is NOT bold, hover IS bold.
    enter_state(&mut h, "txt-diff-rev", "hover");
    let state2 = text_format::state(&h.editor).expect("text_format state");
    assert_eq!(state2.bold, Some(true));
    assert!(text_format::apply(&mut h.editor, &Change::Bold));
    h.idle_frame();
    assert_eq!(
        text_format::state(&h.editor).and_then(|s| s.bold),
        Some(false)
    );
    let hover2 = state_of(&h, "txt-diff-rev", "hover");
    assert_ne!(
        hover2
            .runs
            .as_ref()
            .and_then(|r| r.first())
            .and_then(|r| r.bold),
        Some(true)
    );
    // Normal remains non-bold.
    assert!(matches!(
        &h.editor
            .session
            .course
            .slide("s1")
            .unwrap()
            .object("txt-diff-rev")
            .unwrap()
            .0
            .kind,
        ObjectKind::Text { runs, .. } if runs[0].bold == Some(false)
    ));
}
