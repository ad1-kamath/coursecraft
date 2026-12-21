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

fn composed_text_runs(
    h: &TestHarness,
    obj_id: &str,
    state_name: &str,
) -> Vec<coursecraft_render::ResolvedTextRun> {
    let obj = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object(obj_id)
        .unwrap()
        .0;
    let drawn = coursecraft_render::compose_object(obj, state_name).expect("composed object");
    match drawn.visual {
        coursecraft_render::Visual::Text { runs, .. } => runs,
        _ => panic!("expected text visual"),
    }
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
    let drawn_runs = composed_text_runs(&h, "txt-whole", "hover");
    assert_eq!(drawn_runs.len(), 1);
    assert_eq!(drawn_runs[0].text, "Updated");
    assert!(drawn_runs[0].bold);
    assert!(drawn_runs[0].italic);

    // 2) Partial bold ("Hi **bold**" -> "Hi **bold!**") preserves non-bold + bold runs.
    assert_partial_bold_inline_edit(&mut h);
}

fn assert_partial_bold_inline_edit(h: &mut TestHarness) {
    enter_state(h, "txt-partial", "hover");
    crate::canvas::start_inline_edit(&mut h.editor, "txt-partial");
    if let Some(edit) = h.editor.ui.inline_edit.as_mut() {
        edit.buffer = "Hi bold!".to_owned();
    }
    crate::canvas::commit_inline_edit(&mut h.editor);
    h.idle_frame();

    let st2 = state_of(h, "txt-partial", "hover");
    let runs2 = st2.runs.as_ref().expect("partial runs saved");
    assert_eq!(runs2.len(), 2);
    assert_eq!(runs2[0].text, "Hi ");
    assert_ne!(runs2[0].bold, Some(true));
    assert_eq!(runs2[1].text, "bold!");
    assert_eq!(runs2[1].bold, Some(true));
    let drawn_runs2 = composed_text_runs(h, "txt-partial", "hover");
    assert_eq!(drawn_runs2.len(), 2);
    assert_eq!(drawn_runs2[0].text, "Hi ");
    assert!(!drawn_runs2[0].bold);
    assert_eq!(drawn_runs2[1].text, "bold!");
    assert!(drawn_runs2[1].bold);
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

#[test]
fn m93_t1_toolbar_italic_underline_and_text_panel_routing() {
    let mut h = TestHarness::new(course_for_t1());
    h.editor.ui.ribbon.visible = true;
    enter_state(&mut h, "txt-diff-rev", "hover");

    // Italic and underline toggles reflect and mutate only the custom state.
    assert_eq!(
        text_format::state(&h.editor).and_then(|s| s.italic),
        Some(false)
    );
    assert_eq!(
        text_format::state(&h.editor).and_then(|s| s.underline),
        Some(false)
    );
    assert!(text_format::apply(&mut h.editor, &Change::Italic));
    assert!(text_format::apply(&mut h.editor, &Change::Underline));
    h.idle_frame();
    let st_iu = text_format::state(&h.editor).expect("state after italic+underline");
    assert_eq!(st_iu.italic, Some(true));
    assert_eq!(st_iu.underline, Some(true));
    let ribbon_iu = h.editor.ui.ribbon.text.as_ref().expect("ribbon text state");
    assert_eq!(ribbon_iu.italic, Some(true));
    assert_eq!(ribbon_iu.underline, Some(true));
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
        ObjectKind::Text { runs, .. } if runs[0].italic != Some(true) && runs[0].underline != Some(true)
    ));

    // Properties › Object › Text renders the custom state and routes text-only
    // `text.set` keeping runs.
    crate::panels::open_at(
        &mut h.editor,
        crate::dock::Panel::Properties,
        Some(crate::panels::Section::ObjectText),
    );
    h.idle_frame();
    h.idle_frame();
    assert!(h.find_text("Font").is_some(), "Object › Text shown");

    let hover_state = state_of(&h, "txt-diff-rev", "hover").clone();
    let base_style = coursecraft_course::TextStyle::default();
    let ctx = crate::properties::StateEditCtx {
        slide_id: "s1",
        object_id: "txt-diff-rev",
        state_name: "hover",
        state: &hover_state,
    };
    let view = crate::state_text_route::StateTextView {
        style: &base_style,
        runs: crate::states::effective_state_runs(&hover_state, &[]),
        paragraphs: &[],
        text: std::borrow::Cow::Owned(
            crate::states::state_plain_text(&hover_state).unwrap_or_default(),
        ),
    };
    let (cmd, params) = crate::properties::route_text_set_to_state(
        (
            "text.set",
            serde_json::json!({ "slide": "s1", "object": "txt-diff-rev", "text": "Renamed" }),
        ),
        &ctx,
        &view,
    );
    assert_eq!(cmd, "object.patch_state");
    let routed_runs: Vec<coursecraft_course::TextRun> =
        serde_json::from_value(params["patch"]["runs"].clone()).expect("runs kept on text.set");
    assert_eq!(routed_runs.len(), 1);
    assert_eq!(routed_runs[0].text, "Renamed");
    assert_eq!(routed_runs[0].italic, Some(true));
    assert_eq!(routed_runs[0].underline, Some(true));
}

#[test]
fn m93_t1_state_toggle_bold_off_to_empty_runs_and_back_on() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "c-m93-empty-runs",
            "title": "Empty Runs",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "objects": [{
                        "id": "t1",
                        "frame": { "x": 40.0, "y": 40.0, "w": 300.0, "h": 80.0 },
                        "kind": {
                            "type": "text",
                            "text": "Hello",
                            "style": { "font": "Inter", "size": 24.0, "bold": false, "color": "#111111" },
                            "runs": [{ "text": "Hello", "bold": true }]
                        },
                        "states": [{ "name": "hover" }]
                    }]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");
    let mut h = TestHarness::new(course);
    h.editor.ui.ribbon.visible = true;
    enter_state(&mut h, "t1", "hover");

    // Inherits bold from Normal's runs initially.
    assert_eq!(
        text_format::state(&h.editor).and_then(|s| s.bold),
        Some(true)
    );

    // Turning Bold OFF strips redundant bold:false against style.bold==false -> state.runs == Some([]).
    assert!(text_format::apply(&mut h.editor, &Change::Bold));
    h.idle_frame();
    assert_eq!(state_of(&h, "t1", "hover").runs.as_deref(), Some(&[][..]));
    assert_eq!(
        text_format::state(&h.editor).and_then(|s| s.bold),
        Some(false)
    );
    assert_eq!(
        h.editor.ui.ribbon.text.as_ref().ok().and_then(|s| s.bold),
        Some(false)
    );

    // Turning Bold ON again works cleanly while Normal stays bold.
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
    assert!(matches!(
        &h.editor
            .session
            .course
            .slide("s1")
            .unwrap()
            .object("t1")
            .unwrap()
            .0
            .kind,
        ObjectKind::Text { runs, .. } if runs[0].bold == Some(true)
    ));
}

#[test]
fn m93_t1_ribbon_disables_unsupported_text_ops_in_edit_state_mode() {
    use crate::ribbon::spec::{Action, TextOp};

    let mut h = TestHarness::new(course_for_t1());
    h.editor.ui.ribbon.visible = true;
    enter_state(&mut h, "txt-diff", "hover");

    assert!(crate::ribbon::availability(&h.editor, Action::Text(TextOp::Bold), None).is_ok());
    assert!(
        crate::ribbon::availability(&h.editor, Action::Text(TextOp::TextStyles), None).is_err()
    );
    assert!(
        crate::ribbon::availability(&h.editor, Action::Text(TextOp::ClearFormatting), None)
            .is_err()
    );
    assert!(crate::ribbon::availability(&h.editor, Action::Text(TextOp::Case), None).is_err());
}

#[test]
fn m93_t1_inline_edit_clear_state_text_clears_stale_runs() {
    let mut h = TestHarness::new(course_for_t1());
    enter_state(&mut h, "txt-diff-rev", "hover");

    // Start from state with non-empty `state.runs`, clear buffer to "", and commit.
    assert!(
        state_of(&h, "txt-diff-rev", "hover")
            .runs
            .as_ref()
            .is_some_and(|r| !r.is_empty())
    );
    crate::canvas::start_inline_edit(&mut h.editor, "txt-diff-rev");
    let (edit_snap, style_snap) = {
        let edit = h.editor.ui.inline_edit.as_ref().expect("inline edit");
        let ObjectKind::Text { style, .. } = &h
            .editor
            .session
            .course
            .slide("s1")
            .unwrap()
            .object("txt-diff-rev")
            .unwrap()
            .0
            .kind
        else {
            panic!("expected text");
        };
        (edit.clone(), style.clone())
    };
    crate::canvas::update_inline_edit_buffer(&mut h.editor, &edit_snap, &style_snap, "");
    crate::canvas::commit_inline_edit(&mut h.editor);
    h.idle_frame();

    let st = state_of(&h, "txt-diff-rev", "hover");
    assert_eq!(st.text.as_deref(), Some(""));
    assert!(st.runs.as_ref().is_none_or(Vec::is_empty));
    assert_eq!(crate::states::state_plain_text(st).as_deref(), Some(""));

    // Also verify dirty flush in `text_format::apply` when inline buffer is emptied to "".
    enter_state(&mut h, "txt-diff", "hover");
    crate::canvas::start_inline_edit(&mut h.editor, "txt-diff");
    let (edit_snap2, style_snap2) = {
        let edit = h.editor.ui.inline_edit.as_ref().expect("inline edit");
        let ObjectKind::Text { style, .. } = &h
            .editor
            .session
            .course
            .slide("s1")
            .unwrap()
            .object("txt-diff")
            .unwrap()
            .0
            .kind
        else {
            panic!("expected text");
        };
        (edit.clone(), style.clone())
    };
    crate::canvas::update_inline_edit_buffer(&mut h.editor, &edit_snap2, &style_snap2, "");
    assert!(text_format::apply(
        &mut h.editor,
        &Change::Align(coursecraft_course::Align::Center)
    ));
    h.idle_frame();

    let st2 = state_of(&h, "txt-diff", "hover");
    assert_eq!(st2.text.as_deref(), Some(""));
    assert!(st2.runs.as_ref().is_none_or(Vec::is_empty));
    assert_eq!(crate::states::state_plain_text(st2).as_deref(), Some(""));
}

#[test]
fn m93_t1_state_with_runs_and_no_text_preserves_state_text_on_style_apply() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "c-m93-runs-only",
            "title": "Runs Only",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "objects": [{
                        "id": "t1",
                        "frame": { "x": 40.0, "y": 40.0, "w": 300.0, "h": 80.0 },
                        "kind": {
                            "type": "text",
                            "text": "Hi",
                            "style": { "font": "Inter", "size": 24.0, "color": "#111111" }
                        },
                        "states": [{
                            "name": "hover",
                            "runs": [{ "text": "Longer hover", "italic": true }]
                        }]
                    }]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");
    let mut h = TestHarness::new(course);
    enter_state(&mut h, "t1", "hover");

    assert!(text_format::apply(&mut h.editor, &Change::Bold));
    h.idle_frame();

    let hover = state_of(&h, "t1", "hover");
    let runs = hover.runs.as_ref().expect("hover runs preserved");
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].text, "Longer hover");
    assert_eq!(runs[0].italic, Some(true));
    assert_eq!(runs[0].bold, Some(true));
}

#[test]
fn m93_t2_enter_edit_state_on_normal_shows_banner_and_edits_base() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "c-m93-t2",
            "title": "M93 T2",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [
                    {
                        "id": "s1",
                        "title": "Slide 1",
                        "objects": [
                            {
                                "id": "obj1",
                                "name": "Greeting",
                                "frame": { "x": 40.0, "y": 40.0, "w": 300.0, "h": 80.0 },
                                "kind": {
                                    "type": "text",
                                    "text": "Hello",
                                    "style": { "font": "Inter", "size": 24.0, "color": "#111111" },
                                    "runs": [{ "text": "Hello", "bold": true }]
                                },
                                "states": [{ "name": "hover", "text": "Hover" }]
                            },
                            {
                                "id": "obj2",
                                "name": "Other",
                                "frame": { "x": 400.0, "y": 40.0, "w": 200.0, "h": 80.0 },
                                "kind": {
                                    "type": "text",
                                    "text": "Other",
                                    "style": { "font": "Inter", "size": 24.0, "color": "#111111" }
                                }
                            }
                        ]
                    },
                    {
                        "id": "s2",
                        "title": "Slide 2",
                        "objects": []
                    }
                ]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let mut h = TestHarness::new_with_size(course, (1280.0, 1400.0));
    h.editor.enter_edit_state("s1", "obj1", "normal");
    h.idle_frame();

    let session = h
        .editor
        .ui
        .editing_state
        .as_ref()
        .expect("editing_state active on Normal");
    assert!(session.is_normal());
    assert!(!session.is_custom());
    assert_eq!(session.state_name, "normal");
    assert_eq!(h.editor.ui.preview_state, None);
    assert!(
        h.find_text_containing("Editing state \u{201c}Normal\u{201d} of Greeting")
            .is_some(),
        "Edit-State banner must name Normal and the object"
    );
    assert!(h.find_text("Done editing").is_some());
    let reset_pos = h
        .find_text("Reset overrides")
        .expect("Reset overrides button");
    let reset_tip = h.probe_tooltip(reset_pos);
    assert_eq!(
        reset_tip.as_deref(),
        Some("No overrides to reset"),
        "Reset overrides must be disabled on Normal"
    );

    // Format inspector controls are unlocked (no STATE_LOCK_TOOLTIP) and mutate the base object.
    assert_normal_inspector_unlocked_and_edits_base(&mut h);

    // Inline edit mutates base object directly.
    crate::canvas::start_inline_edit(&mut h.editor, "obj1");
    {
        let edit = h.editor.ui.inline_edit.as_mut().expect("inline edit");
        assert!(
            edit.state_name.is_none(),
            "inline edit on Normal must target base object"
        );
        edit.buffer = "Hello World".to_owned();
    }
    crate::canvas::commit_inline_edit(&mut h.editor);
    h.idle_frame();

    // Toolbar/text_format mutates base object directly.
    assert!(text_format::apply(&mut h.editor, &Change::Underline));
    h.idle_frame();

    // Nudge mutates base frame directly.
    h.editor.nudge_selection(10.0, 5.0);
    h.idle_frame();

    let (obj1, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object("obj1")
        .unwrap();
    assert!(
        !obj1.states.iter().any(|st| st.name == "normal"),
        "must never create a 'normal' entry in obj.states"
    );
    assert_eq!(obj1.name, "Hero");
    assert_eq!(obj1.frame.x, 50.0);
    assert_eq!(obj1.frame.y, 45.0);
    match &obj1.kind {
        ObjectKind::Text { text, runs, .. } => {
            assert_eq!(text, "Hello World");
            assert!(runs.iter().any(|r| r.underline == Some(true)));
        }
        _ => panic!("expected text object"),
    }

    assert_normal_edit_state_exits_cleanly(&mut h);
}

fn assert_normal_inspector_unlocked_and_edits_base(h: &mut TestHarness) {
    h.editor.ui.properties_tab = crate::PropertiesTab::Object;
    h.idle_frame();
    let pos_label = h
        .scroll_right_panel_to("Position")
        .expect("Position row in Format tab");
    let pos_tip = h.probe_tooltip(pos_label + egui::vec2(80.0, 0.0));
    assert_ne!(
        pos_tip.as_deref(),
        Some(crate::STATE_LOCK_TOOLTIP),
        "Position controls must remain unlocked while editing Normal"
    );
    let name_label = h
        .scroll_right_panel_to("Name")
        .expect("Name row in Format tab");
    let name_field = name_label + egui::vec2(110.0, 0.0);
    let name_tip = h.probe_tooltip(name_field);
    assert_ne!(
        name_tip.as_deref(),
        Some(crate::STATE_LOCK_TOOLTIP),
        "Name control must remain unlocked while editing Normal"
    );
    h.set_field(name_field, "Hero");
    assert!(
        h.editor
            .ui
            .editing_state
            .as_ref()
            .is_some_and(StateEditSession::is_normal),
        "inspector edit on Normal must keep Edit-State Mode active"
    );
    assert!(
        h.find_text_containing("Editing state \u{201c}Normal\u{201d} of Hero")
            .is_some(),
        "banner must reflect base object rename made via inspector"
    );
    h.editor.ui.properties_tab = crate::PropertiesTab::Animations;
    h.idle_frame();
    assert!(
        h.find_text_containing("Shared across all states").is_none(),
        "Animate tab must not be locked while editing Normal"
    );
    h.editor.ui.properties_tab = crate::PropertiesTab::Object;
    h.idle_frame();
}

fn assert_normal_edit_state_exits_cleanly(h: &mut TestHarness) {
    // Exit via Esc.
    h.press(egui::Key::Escape, egui::Modifiers::NONE);
    h.idle_frame();
    assert!(h.editor.ui.editing_state.is_none());
    assert_eq!(h.editor.selection.object.as_deref(), Some("obj1"));

    // Re-enter and exit via Done editing button.
    h.editor.enter_edit_state("s1", "obj1", "normal");
    h.idle_frame();
    assert!(h.editor.ui.editing_state.is_some());
    let done_pos = h.find_text("Done editing").expect("Done editing button");
    h.click_at(done_pos);
    h.idle_frame();
    assert!(h.editor.ui.editing_state.is_none());

    // Re-enter and exit by selecting another object.
    h.editor.enter_edit_state("s1", "obj1", "normal");
    h.idle_frame();
    assert!(h.editor.ui.editing_state.is_some());
    h.editor.selection.set_many(["obj2".to_owned()]);
    h.idle_frame();
    assert!(h.editor.ui.editing_state.is_none());

    // Re-enter and exit by changing slide.
    h.editor.enter_edit_state("s1", "obj1", "normal");
    h.idle_frame();
    assert!(h.editor.ui.editing_state.is_some());
    h.editor.selection.slide = "s2".to_owned();
    h.editor.selection.clear_objects();
    h.idle_frame();
    assert!(h.editor.ui.editing_state.is_none());
}

#[test]
fn m93_t2_normal_edit_state_ignores_hostile_normal_entry_and_previews_non_normal_initial() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "c-m93-t2-hostile",
            "title": "M93 T2 Hostile",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide 1",
                    "objects": [{
                        "id": "obj1",
                        "name": "Card",
                        "initial_state": "hover",
                        "frame": { "x": 40.0, "y": 40.0, "w": 240.0, "h": 80.0 },
                        "kind": {
                            "type": "shape",
                            "shape": "rectangle",
                            "fill": "#EEEEEE"
                        },
                        "states": [
                            { "name": "hover", "fill": "#00AA00" },
                            { "name": "normal", "fill": "#FF0000" }
                        ]
                    }]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course JSON");

    let mut h = TestHarness::new_with_size(course, (1280.0, 1400.0));
    h.editor.enter_edit_state("s1", "obj1", "normal");
    h.idle_frame();

    assert!(
        h.editor
            .ui
            .editing_state
            .as_ref()
            .is_some_and(StateEditSession::is_normal),
        "editing_state must stay active on Normal"
    );
    assert_eq!(
        h.editor.ui.preview_state.as_deref(),
        Some("normal"),
        "entering Normal on an object with initial_state != 'normal' must preview 'normal'"
    );

    let reset_pos = h
        .find_text("Reset overrides")
        .expect("Reset overrides button");
    let tip = h.probe_tooltip(reset_pos);
    assert_eq!(
        tip.as_deref(),
        Some("No overrides to reset"),
        "hostile 'normal' state entry must not enable Reset overrides on Normal"
    );
    let rev_before = h.editor.session.revision;
    h.click_at(reset_pos);
    h.idle_frame();
    assert_eq!(
        h.editor.session.revision, rev_before,
        "clicking disabled Reset overrides on Normal must not dispatch object.patch_state"
    );
}

fn course_for_t2() -> Course {
    Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "c-m93-t2",
            "title": "M93 T2",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [
                    {
                        "id": "s1",
                        "title": "Slide 1",
                        "objects": [
                            {
                                "id": "btn1",
                                "name": "Button 1",
                                "frame": { "x": 80.0, "y": 80.0, "w": 220.0, "h": 60.0 },
                                "kind": {
                                    "type": "button",
                                    "label": "NormalLabel",
                                    "fill": "#1166CC",
                                    "style": { "font": "Inter", "size": 18.0, "color": "#FFFFFF" }
                                },
                                "states": [
                                    { "name": "hover", "text": "HoverLabel", "fill": "#2288EE" }
                                ]
                            },
                            {
                                "id": "plain1",
                                "name": "Plain 1",
                                "frame": { "x": 360.0, "y": 80.0, "w": 220.0, "h": 60.0 },
                                "kind": {
                                    "type": "button",
                                    "label": "PlainLabel",
                                    "fill": "#444444",
                                    "style": { "font": "Inter", "size": 18.0, "color": "#FFFFFF" }
                                },
                                "states": []
                            }
                        ]
                    },
                    {
                        "id": "s2",
                        "title": "Slide 2",
                        "objects": []
                    }
                ]
            }]
        })
        .to_string(),
    )
    .expect("valid course")
}

#[test]
fn m93_t2_edit_state_enabled_on_normal_card_and_enters_mode() {
    let mut h = TestHarness::new_with_size(course_for_t2(), (1280.0, 1000.0));
    h.editor.selection.set_many(["plain1".to_owned()]);
    h.editor.ui.bottom_tab = crate::BottomTab::States;
    h.idle_frame();

    let edit_pos = h
        .find_text("Edit state")
        .expect("Edit state button must appear for Normal-only object");
    h.click_at(edit_pos);
    h.idle_frame();

    let session = h
        .editor
        .ui
        .editing_state
        .as_ref()
        .expect("clicking Edit state on Normal must enter StateEditSession");
    assert_eq!(session.object_id, "plain1");
    assert_eq!(session.state_name, "normal");
    assert!(
        h.find_text_containing("Editing state \u{201c}Normal\u{201d} of Plain 1")
            .is_some(),
        "canvas banner must name Normal"
    );
}

#[test]
fn m93_t2_clicking_state_cards_switches_edited_state_without_leaving() {
    let mut h = TestHarness::new_with_size(course_for_t2(), (1280.0, 1000.0));
    h.editor.selection.set_many(["btn1".to_owned()]);
    h.editor.ui.bottom_tab = crate::BottomTab::States;
    h.idle_frame();

    let edit_pos = h.find_text("Edit state").expect("Edit state button");
    h.click_at(edit_pos);
    h.idle_frame();
    assert_eq!(
        h.editor
            .ui
            .editing_state
            .as_ref()
            .map(|s| s.state_name.as_str()),
        Some("normal")
    );

    let hover_card = *h
        .editor
        .ui
        .states
        .state_row_rects
        .get("hover")
        .expect("hover card rect");
    h.click_at(hover_card.center());
    h.idle_frame();
    assert_eq!(
        h.editor
            .ui
            .editing_state
            .as_ref()
            .map(|s| s.state_name.as_str()),
        Some("hover"),
        "clicking hover card must stay in Edit-State Mode and switch to hover"
    );
    assert_eq!(h.editor.ui.preview_state.as_deref(), Some("hover"));
    let slide_rect = h.editor.ui.last_slide_rect.expect("slide rect");
    assert!(
        h.find_text_in("HoverLabel", slide_rect).is_some(),
        "canvas must draw hover state immediately"
    );

    let normal_card = *h
        .editor
        .ui
        .states
        .state_row_rects
        .get("normal")
        .expect("normal card rect");
    h.click_at(normal_card.center());
    h.idle_frame();
    assert_eq!(
        h.editor
            .ui
            .editing_state
            .as_ref()
            .map(|s| s.state_name.as_str()),
        Some("normal"),
        "clicking normal card must stay in Edit-State Mode and switch to normal"
    );
    assert_eq!(h.editor.ui.preview_state, None);
    let slide_rect = h.editor.ui.last_slide_rect.expect("slide rect");
    assert!(
        h.find_text_in("NormalLabel", slide_rect).is_some(),
        "canvas must draw Normal state immediately"
    );
}

#[test]
fn m93_t2_adding_preset_and_custom_state_while_editing_switches_to_it() {
    let mut h = TestHarness::new_with_size(course_for_t2(), (1280.0, 1000.0));
    h.editor.selection.set_many(["plain1".to_owned()]);
    h.editor.ui.bottom_tab = crate::BottomTab::States;
    h.idle_frame();

    let edit_pos = h.find_text("Edit state").expect("Edit state button");
    h.click_at(edit_pos);
    h.idle_frame();
    assert_eq!(
        h.editor
            .ui
            .editing_state
            .as_ref()
            .map(|s| s.state_name.as_str()),
        Some("normal")
    );

    // Click preset "+ Hover" chip while editing Normal.
    let hover_chip = h.find_text("+ Hover").expect("+ Hover chip");
    h.click_at(hover_chip);
    h.idle_frame();
    assert!(
        h.editor
            .session
            .course
            .slide("s1")
            .and_then(|s| s.object("plain1"))
            .is_some_and(|(o, _)| o.has_state("hover")),
        "hover state must be created"
    );
    assert_eq!(
        h.editor
            .ui
            .editing_state
            .as_ref()
            .map(|s| s.state_name.as_str()),
        Some("hover"),
        "adding preset state while editing must switch editing to it"
    );

    // Click "+ New state" while editing "hover", enter "active", click Add.
    let new_chip = h.find_text("+ New state").expect("+ New state button");
    h.click_at(new_chip);
    h.idle_frame();

    let input_rect = h
        .editor
        .ui
        .states
        .new_state_name_rect
        .expect("new state name input");
    h.click_at(input_rect.center());
    h.type_text("active");
    h.idle_frame();

    let add_rect = h.editor.ui.states.add_button_rect.expect("Add button");
    h.click_at(add_rect.center());
    h.idle_frame();

    assert!(
        h.editor
            .session
            .course
            .slide("s1")
            .and_then(|s| s.object("plain1"))
            .is_some_and(|(o, _)| o.has_state("active")),
        "custom state 'active' must be created"
    );
    assert_eq!(
        h.editor
            .ui
            .editing_state
            .as_ref()
            .map(|s| s.state_name.as_str()),
        Some("active"),
        "adding custom state while editing must switch editing to it"
    );
}

#[test]
fn m93_t2_leaving_mode_works_via_done_esc_select_other_and_change_slide() {
    let mut h = TestHarness::new_with_size(course_for_t2(), (1280.0, 1000.0));
    h.editor.ui.bottom_tab = crate::BottomTab::States;

    for state_name in ["normal", "hover"] {
        // 1) Done editing button
        h.editor.enter_edit_state("s1", "btn1", state_name);
        h.idle_frame();
        assert!(h.editor.ui.editing_state.is_some());
        let done_pos = h.find_text("Done editing").expect("Done editing button");
        h.click_at(done_pos);
        h.idle_frame();
        assert!(
            h.editor.ui.editing_state.is_none(),
            "Done editing must exit from {state_name}"
        );

        // 2) Esc key
        h.editor.enter_edit_state("s1", "btn1", state_name);
        h.idle_frame();
        assert!(h.editor.ui.editing_state.is_some());
        h.press(egui::Key::Escape, egui::Modifiers::NONE);
        h.idle_frame();
        assert!(
            h.editor.ui.editing_state.is_none(),
            "Esc must exit from {state_name}"
        );

        // 3) Select another object
        h.editor.enter_edit_state("s1", "btn1", state_name);
        h.idle_frame();
        assert!(h.editor.ui.editing_state.is_some());
        h.editor.selection.set_many(["plain1".to_owned()]);
        h.idle_frame();
        assert!(
            h.editor.ui.editing_state.is_none(),
            "selecting another object must exit from {state_name}"
        );

        // 4) Change slide
        h.editor.enter_edit_state("s1", "btn1", state_name);
        h.idle_frame();
        assert!(h.editor.ui.editing_state.is_some());
        h.editor.selection.slide = "s2".to_owned();
        h.idle_frame();
        assert!(
            h.editor.ui.editing_state.is_none(),
            "changing slide must exit from {state_name}"
        );
        h.editor.selection.slide = "s1".to_owned();
        h.idle_frame();
    }
}

#[test]
fn m93_t2_edit_state_on_hidden_initial_or_preview_enters_normal() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "c-m93-t2-hidden",
            "title": "M93 T2 Hidden",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide 1",
                    "objects": [{
                        "id": "hid1",
                        "name": "Hidden Box",
                        "initial_state": "hidden",
                        "frame": { "x": 80.0, "y": 80.0, "w": 220.0, "h": 60.0 },
                        "kind": {
                            "type": "button",
                            "label": "NormalLabel",
                            "fill": "#1166CC",
                            "style": { "font": "Inter", "size": 18.0, "color": "#FFFFFF" }
                        },
                        "states": []
                    }]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let mut h = TestHarness::new_with_size(course, (1280.0, 1000.0));
    h.editor.selection.set_many(["hid1".to_owned()]);
    h.editor.ui.bottom_tab = crate::BottomTab::States;
    h.idle_frame();

    // 1) initial_state == "hidden", preview_state == None -> clicking "Edit state" enters Normal.
    let edit_pos = h.find_text("Edit state").expect("Edit state button");
    h.click_at(edit_pos);
    h.idle_frame();
    let session = h
        .editor
        .ui
        .editing_state
        .as_ref()
        .expect("clicking Edit state when initial_state == 'hidden' must enter Normal");
    assert_eq!(session.object_id, "hid1");
    assert_eq!(session.state_name, "normal");
    assert_eq!(h.editor.ui.preview_state.as_deref(), Some("normal"));

    // 2) preview_state == Some("hidden") -> clicking "Edit state" also enters Normal.
    h.editor.exit_edit_state();
    h.editor.ui.preview_state = Some("hidden".to_owned());
    h.idle_frame();
    let edit_pos2 = h.find_text("Edit state").expect("Edit state button");
    h.click_at(edit_pos2);
    h.idle_frame();
    let session2 = h
        .editor
        .ui
        .editing_state
        .as_ref()
        .expect("clicking Edit state when preview_state == Some('hidden') must enter Normal");
    assert_eq!(session2.object_id, "hid1");
    assert_eq!(session2.state_name, "normal");
    assert_eq!(h.editor.ui.preview_state.as_deref(), Some("normal"));
}

#[test]
fn m93_t2_clicking_card_in_edit_mode_keeps_delete_working() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "c-m93-t2-del",
            "title": "M93 T2 Delete",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide 1",
                    "objects": [{
                        "id": "btn1",
                        "name": "Button 1",
                        "frame": { "x": 80.0, "y": 80.0, "w": 220.0, "h": 60.0 },
                        "kind": {
                            "type": "button",
                            "label": "NormalLabel",
                            "fill": "#1166CC",
                            "style": { "font": "Inter", "size": 18.0, "color": "#FFFFFF" }
                        },
                        "states": [{
                            "name": "hover",
                            "text": "HoverLabel",
                            "fill": "#2288EE",
                            "extras": [{
                                "id": "extra_1",
                                "name": "Badge",
                                "kind": {
                                    "type": "shape",
                                    "shape": "rectangle",
                                    "fill": "#FF0000"
                                },
                                "frame": { "x": 20.0, "y": 10.0, "w": 40.0, "h": 30.0 }
                            }]
                        }]
                    }]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let mut h = TestHarness::new_with_size(course, (1280.0, 1000.0));
    h.editor.ui.bottom_tab = crate::BottomTab::States;
    h.editor.enter_edit_state("s1", "btn1", "normal");
    h.idle_frame();

    let hover_card = *h
        .editor
        .ui
        .states
        .state_row_rects
        .get("hover")
        .expect("hover card rect");
    h.click_at(hover_card.center());
    h.idle_frame();

    assert_eq!(
        h.editor
            .ui
            .editing_state
            .as_ref()
            .map(|s| s.state_name.as_str()),
        Some("hover")
    );
    assert!(
        !h.editor.ui.states.card_strip_focused,
        "clicking a state card in Edit-State Mode must not steal Delete focus to the card strip"
    );

    if let Some(session) = h.editor.ui.editing_state.as_mut() {
        session.selected_extra = Some("extra_1".to_owned());
    }
    h.idle_frame();

    h.press(egui::Key::Delete, egui::Modifiers::NONE);
    h.idle_frame();

    assert!(
        state_of(&h, "btn1", "hover").extras.is_empty(),
        "Delete key must remove the selected state extra after clicking a state card"
    );
}

#[test]
fn m93_t2_normal_card_menu_and_double_click_enter_and_flush_edits() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "c-m93-t2-card-entry",
            "title": "M93 T2 Card Entry",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide 1",
                    "objects": [
                        {
                            "id": "btn1",
                            "name": "Button 1",
                            "frame": { "x": 80.0, "y": 80.0, "w": 220.0, "h": 60.0 },
                            "kind": {
                                "type": "button",
                                "label": "NormalLabel",
                                "fill": "#1166CC",
                                "style": { "font": "Inter", "size": 18.0, "color": "#FFFFFF" }
                            },
                            "states": [
                                { "name": "hover", "text": "HoverLabel", "fill": "#2288EE" }
                            ]
                        },
                        {
                            "id": "img1",
                            "name": "Hero Image",
                            "frame": { "x": 360.0, "y": 80.0, "w": 200.0, "h": 120.0 },
                            "kind": {
                                "type": "image",
                                "src": "media/hero.png",
                                "alt": "Hero"
                            },
                            "states": [
                                { "name": "hover" }
                            ]
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    const TINY_PNG: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00,
        0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49,
        0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];

    let mut h = TestHarness::new_with_size(course, (1280.0, 1000.0));
    h.editor
        .media
        .push("media/hero.png".to_owned(), std::sync::Arc::from(TINY_PNG));
    h.editor.selection.set_many(["btn1".to_owned()]);
    h.editor.ui.bottom_tab = crate::BottomTab::States;
    h.idle_frame();

    // 1) Double-clicking the Normal card enters Edit-State Mode on Normal.
    let normal_card = *h
        .editor
        .ui
        .states
        .state_row_rects
        .get("normal")
        .expect("normal card rect");
    let thumb_pt = egui::pos2(normal_card.center().x, normal_card.min.y + 30.0);
    h.double_click_at(thumb_pt);
    h.idle_frame();
    assert_eq!(
        h.editor
            .ui
            .editing_state
            .as_ref()
            .map(|s| (s.object_id.as_str(), s.state_name.as_str())),
        Some(("btn1", "normal")),
        "double-clicking the Normal card must enter Edit-State Mode on Normal"
    );

    // 2) Normal card `⋯ -> Edit state` switches from hover to Normal and flushes an active inline edit.
    h.editor.enter_edit_state("s1", "btn1", "hover");
    h.idle_frame();
    let normal_card = *h
        .editor
        .ui
        .states
        .state_row_rects
        .get("normal")
        .expect("normal card rect");
    let menu_pos = egui::pos2(normal_card.max.x - 18.0, normal_card.max.y - 16.0);
    h.click_at(menu_pos);
    h.idle_frame();
    let edit_positions = h.find_texts("Edit state");
    assert!(
        !edit_positions.is_empty(),
        "Normal card ⋯ menu must offer Edit state"
    );
    let menu_edit_pos = edit_positions
        .into_iter()
        .min_by(|a, b| {
            a.distance(menu_pos)
                .partial_cmp(&b.distance(menu_pos))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .expect("menu Edit state button");

    // Start an uncommitted inline edit on hover right before clicking `⋯ -> Edit state`.
    crate::canvas::start_inline_edit(&mut h.editor, "btn1");
    if let Some(edit) = h.editor.ui.inline_edit.as_mut() {
        edit.buffer = "HoverFlushed".to_owned();
    }
    h.click_at(menu_edit_pos);
    h.idle_frame();

    assert_eq!(
        h.editor
            .ui
            .editing_state
            .as_ref()
            .map(|s| s.state_name.as_str()),
        Some("normal"),
        "Normal card ⋯ -> Edit state must switch editing to Normal"
    );
    assert!(
        h.editor.ui.inline_edit.is_none(),
        "inline edit must be committed and cleared"
    );
    assert_eq!(
        state_of(&h, "btn1", "hover").text.as_deref(),
        Some("HoverFlushed"),
        "switching states via ⋯ -> Edit state must flush active inline edit to the previous state"
    );

    // 3) Switching states via `⋯ -> Edit state` clears an active image crop session.
    h.editor.exit_edit_state();
    h.editor.selection.set_many(["img1".to_owned()]);
    h.editor.enter_edit_state("s1", "img1", "hover");
    h.idle_frame();
    assert!(h.editor.start_crop("img1"), "start_crop should succeed");
    h.idle_frame();
    assert!(h.editor.ui.crop_edit.is_some());

    let normal_card = *h
        .editor
        .ui
        .states
        .state_row_rects
        .get("normal")
        .expect("normal card rect");
    let menu_pos = egui::pos2(normal_card.max.x - 18.0, normal_card.max.y - 16.0);
    h.click_at(menu_pos);
    h.idle_frame();
    let menu_edit_pos = h
        .find_texts("Edit state")
        .into_iter()
        .min_by(|a, b| {
            a.distance(menu_pos)
                .partial_cmp(&b.distance(menu_pos))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .expect("menu Edit state button for img1");
    h.click_at(menu_edit_pos);
    h.idle_frame();

    assert_eq!(
        h.editor
            .ui
            .editing_state
            .as_ref()
            .map(|s| (s.object_id.as_str(), s.state_name.as_str())),
        Some(("img1", "normal"))
    );
    assert!(
        h.editor.ui.crop_edit.is_none(),
        "switching states via ⋯ -> Edit state must clear stale crop_edit"
    );
    assert!(
        h.editor.ui.crop_drag.is_none(),
        "switching states via ⋯ -> Edit state must clear stale crop_drag"
    );
}

#[test]
fn m93_t3_single_edit_done_button_at_header_start_toggles_in_place() {
    let mut h = TestHarness::new_with_size(course_for_t2(), (1366.0, 768.0));
    h.editor.selection.set_many(["btn1".to_owned()]);
    h.editor.ui.bottom_tab = crate::BottomTab::States;
    h.idle_frame();

    let edit_rect = h
        .editor
        .ui
        .states
        .edit_toggle_rect
        .expect("edit_toggle_rect outside Edit-State Mode");
    let on_header_row = |pos: egui::Pos2| pos.y >= edit_rect.min.y && pos.y <= edit_rect.max.y;
    let obj_name_pos = h
        .find_texts("Button 1")
        .into_iter()
        .find(|&p| on_header_row(p))
        .expect("object display name 'Button 1' on the States header row");
    let initial_label_pos = h
        .find_texts("Initial")
        .into_iter()
        .find(|&p| on_header_row(p))
        .expect("Initial label on the States header row");
    assert!(
        edit_rect.max.x < obj_name_pos.x && obj_name_pos.x < initial_label_pos.x,
        "Edit state button ({edit_rect:?}) must sit at the start (left) of the States header before object name ({obj_name_pos:?}) and Initial ({initial_label_pos:?})"
    );
    assert_eq!(
        h.find_texts("Edit state").len(),
        1,
        "only one Edit state button should appear in the States header"
    );
    assert!(
        h.find_text("Done").is_none(),
        "Done button must not appear before entering Edit-State Mode"
    );

    // Click "Edit state" -> enters Edit-State Mode; same spot now reads "Done", banner shows "Done editing".
    let toggle_center = edit_rect.center();
    h.click_at(toggle_center);
    h.idle_frame();

    assert!(
        h.editor.ui.editing_state.is_some(),
        "clicking Edit state must enter Edit-State Mode"
    );
    let done_rect = h
        .editor
        .ui
        .states
        .edit_toggle_rect
        .expect("edit_toggle_rect inside Edit-State Mode");
    assert!(
        (done_rect.min.x - edit_rect.min.x).abs() < 1.0
            && (done_rect.min.y - edit_rect.min.y).abs() < 1.0
            && (done_rect.height() - edit_rect.height()).abs() < 1.0,
        "Done button ({done_rect:?}) must occupy the exact same leading spot and height as Edit state ({edit_rect:?})"
    );
    let done_pos = h
        .find_text("Done")
        .expect("Done toggle button in States header");
    assert!(
        done_rect.contains(done_pos),
        "Done text ({done_pos:?}) must be inside edit_toggle_rect ({done_rect:?})"
    );
    assert!(
        h.find_text("Edit state").is_none(),
        "Edit state button must be replaced by Done in Edit-State Mode"
    );
    assert!(
        h.find_text("Done editing").is_some(),
        "canvas banner must still show Done editing"
    );

    // Click "Done" at the exact same spot -> exits Edit-State Mode, returns to "Edit state".
    h.click_at(toggle_center);
    h.idle_frame();

    assert!(
        h.editor.ui.editing_state.is_none(),
        "clicking Done at the same spot must exit Edit-State Mode"
    );
    assert!(
        h.find_text("Edit state").is_some(),
        "button must return to Edit state after exiting"
    );
    assert!(
        h.find_text("Done").is_none(),
        "Done button must disappear after exiting Edit-State Mode"
    );

    // Re-enter Edit-State Mode and exit via the canvas banner's "Done editing" button.
    h.click_at(toggle_center);
    h.idle_frame();
    assert!(
        h.editor.ui.editing_state.is_some(),
        "re-entering Edit-State Mode via header toggle must succeed"
    );
    let banner_done_pos = h
        .find_text("Done editing")
        .expect("Done editing button in canvas banner");
    h.click_at(banner_done_pos);
    h.idle_frame();

    assert!(
        h.editor.ui.editing_state.is_none(),
        "clicking canvas banner 'Done editing' must exit Edit-State Mode"
    );
    assert!(
        h.find_text("Done editing").is_none(),
        "canvas banner must disappear after clicking Done editing"
    );
    assert!(
        h.find_text("Edit state").is_some() && h.find_text("Done").is_none(),
        "States header toggle must flip back to Edit state after banner exit"
    );

    // Deselecting all objects must clear edit_toggle_rect rather than keeping a stale rect.
    h.editor.selection.clear_objects();
    h.idle_frame();
    assert!(
        h.editor.ui.states.edit_toggle_rect.is_none(),
        "edit_toggle_rect must be cleared when no object is selected"
    );
}

fn assert_header_chips_and_card(
    h: &mut TestHarness,
    ctx_desc: &str,
    docked: bool,
    container: egui::Rect,
    toggle_rect: egui::Rect,
    header_rects: &mut Vec<(String, egui::Rect)>,
) {
    let win = h.screen_rect;
    let mut chip_rects = Vec::new();
    for chip_label in [
        "+ Hover",
        "+ Down",
        "+ Selected",
        "+ Visited",
        "+ Disabled",
        "+ New state",
    ] {
        let (pos, clip) = h
            .find_texts_clipped(chip_label)
            .into_iter()
            .find(|(pos, _)| container.contains(*pos))
            .unwrap_or_else(|| panic!("{ctx_desc}: missing chip '{chip_label}'"));
        assert!(
            win.contains(pos) && clip.contains(pos) && container.contains(pos),
            "{ctx_desc}: '{chip_label}' at {pos:?} must be visible inside clip {clip:?}, container {container:?}, window {win:?}"
        );
        let chip_rect = h
            .last_widgets
            .iter()
            .find(|n| {
                n.role == egui::accesskit::Role::Button
                    && n.label.as_deref() == Some(chip_label)
                    && n.bounds.contains(pos)
            })
            .map(|n| n.bounds)
            .unwrap_or_else(|| panic!("{ctx_desc}: missing Button widget node for '{chip_label}'"));
        assert!(
            container.contains_rect(chip_rect)
                && win.contains_rect(chip_rect)
                && clip.contains_rect(chip_rect.shrink(1.0)),
            "{ctx_desc}: chip '{chip_label}' rect {chip_rect:?} must fit inside clip {clip:?}, container {container:?}, window {win:?}"
        );
        chip_rects.push(chip_rect);
        header_rects.push((chip_label.to_owned(), chip_rect));
    }

    let first_chip_y = chip_rects[0].center().y;
    for rect in &chip_rects[1..] {
        assert!(
            (rect.center().y - first_chip_y).abs() < 4.0,
            "{ctx_desc}: chips should sit on a single row (first y={first_chip_y:.1}, got {rect:?})"
        );
    }
    if docked {
        assert!(
            (first_chip_y - toggle_rect.center().y).abs() > 16.0,
            "{ctx_desc}: docked layout should use the narrow two-row header"
        );
    } else {
        assert!(
            (first_chip_y - toggle_rect.center().y).abs() < 4.0,
            "{ctx_desc}: wide fixed layout should keep chips on the single header row"
        );
    }

    for i in 0..header_rects.len() {
        for j in (i + 1)..header_rects.len() {
            let (name_a, rect_a) = &header_rects[i];
            let (name_b, rect_b) = &header_rects[j];
            assert!(
                !rect_a.intersects(*rect_b),
                "{ctx_desc}: header controls '{name_a}' ({rect_a:?}) and '{name_b}' ({rect_b:?}) must not overlap"
            );
        }
    }

    let normal_card = *h
        .editor
        .ui
        .states
        .state_row_rects
        .get("normal")
        .unwrap_or_else(|| panic!("{ctx_desc}: missing normal card rect"));
    assert!(
        normal_card.width() > 40.0 && normal_card.height() > 40.0,
        "{ctx_desc}: normal card rect must be non-empty: {normal_card:?}"
    );
    let visible_card = normal_card.intersect(container).intersect(win);
    assert!(
        visible_card.width() > 40.0 && visible_card.height() > 40.0,
        "{ctx_desc}: normal card {normal_card:?} visible region {visible_card:?} inside {container:?} must be clickable"
    );
    for (name, rect) in header_rects.iter() {
        assert!(
            !rect.intersects(normal_card),
            "{ctx_desc}: header control '{name}' ({rect:?}) must not overlap normal card ({normal_card:?})"
        );
    }
}

fn assert_states_header_reachable(
    h: &mut TestHarness,
    docked: bool,
    w: f32,
    h_px: f32,
    mode_label: &str,
) {
    let layout_label = if docked { "docked+ribbon" } else { "fixed" };
    let ctx_desc = format!("{w}x{h_px} {layout_label} ({mode_label})");
    let win = h.screen_rect;
    let container = if docked {
        let dock_rect = h
            .editor
            .ui
            .dock
            .rect(crate::dock::Panel::States)
            .unwrap_or_else(|| panic!("{ctx_desc}: missing docked States panel rect"));
        assert!(
            win.contains_rect(dock_rect),
            "{ctx_desc}: docked States rect {dock_rect:?} must be inside window {win:?}"
        );
        dock_rect
    } else {
        win
    };

    let toggle_rect = h
        .editor
        .ui
        .states
        .edit_toggle_rect
        .unwrap_or_else(|| panic!("{ctx_desc}: missing edit_toggle_rect"));
    assert!(
        toggle_rect.width() > 20.0 && toggle_rect.height() > 20.0,
        "{ctx_desc}: toggle rect must be non-empty: {toggle_rect:?}"
    );
    assert!(
        container.contains_rect(toggle_rect) && win.contains_rect(toggle_rect),
        "{ctx_desc}: toggle rect {toggle_rect:?} must fit inside container {container:?} and window {win:?}"
    );

    let mut header_rects: Vec<(String, egui::Rect)> =
        vec![("Edit state/Done".to_owned(), toggle_rect)];

    let (initial_pos, initial_clip) = h
        .find_texts_clipped("Initial")
        .into_iter()
        .find(|(pos, _)| container.contains(*pos))
        .unwrap_or_else(|| panic!("{ctx_desc}: missing 'Initial' inside {container:?}"));
    assert!(
        win.contains(initial_pos)
            && initial_clip.contains(initial_pos)
            && container.contains(initial_pos),
        "{ctx_desc}: 'Initial' at {initial_pos:?} must be visible inside clip {initial_clip:?}, container {container:?}, window {win:?}"
    );
    let initial_label_rect = h
        .last_widgets
        .iter()
        .find(|n| n.label.as_deref() == Some("Initial") && container.contains_rect(n.bounds))
        .map(|n| n.bounds)
        .unwrap_or_else(|| egui::Rect::from_center_size(initial_pos, egui::vec2(28.0, 14.0)));
    header_rects.push(("Initial".to_owned(), initial_label_rect));

    let (combo_text_pos, combo_clip) = h
        .find_texts_clipped("normal")
        .into_iter()
        .find(|(pos, _)| {
            container.contains(*pos) && pos.y >= toggle_rect.min.y && pos.y <= toggle_rect.max.y
        })
        .unwrap_or_else(|| panic!("{ctx_desc}: missing Initial combo text 'normal' on header row"));
    assert!(
        win.contains(combo_text_pos)
            && combo_clip.contains(combo_text_pos)
            && container.contains(combo_text_pos),
        "{ctx_desc}: Initial combo text at {combo_text_pos:?} clipped by {combo_clip:?}"
    );
    let combo_rect = h
        .last_widgets
        .iter()
        .find(|n| {
            n.bounds.contains(combo_text_pos)
                && matches!(
                    n.role,
                    egui::accesskit::Role::ComboBox | egui::accesskit::Role::Button
                )
        })
        .map(|n| n.bounds)
        .unwrap_or_else(|| {
            panic!("{ctx_desc}: missing widget node for Initial combo at {combo_text_pos:?}")
        });
    assert!(
        container.contains_rect(combo_rect) && win.contains_rect(combo_rect),
        "{ctx_desc}: Initial combo {combo_rect:?} must fit inside container {container:?} and window {win:?}"
    );
    header_rects.push(("Initial combo".to_owned(), combo_rect));

    if docked {
        let collapse_rect = h
            .last_widgets
            .iter()
            .find(|n| {
                n.role == egui::accesskit::Role::Button
                    && n.label.as_deref() == Some("Collapse bottom panel")
                    && container.contains_rect(n.bounds)
            })
            .map(|n| n.bounds)
            .unwrap_or_else(|| {
                panic!(
                    "{ctx_desc}: missing docked 'Collapse bottom panel' button inside {container:?}"
                )
            });
        assert!(
            win.contains_rect(collapse_rect) && container.contains_rect(collapse_rect),
            "{ctx_desc}: collapse button {collapse_rect:?} must fit inside container {container:?}"
        );
        header_rects.push(("Collapse bottom panel".to_owned(), collapse_rect));
    }

    assert_header_chips_and_card(
        h,
        &ctx_desc,
        docked,
        container,
        toggle_rect,
        &mut header_rects,
    );
}

#[test]
fn m93_t3_states_header_reachable_at_three_window_sizes() {
    for docked in [true, false] {
        let layout_label = if docked { "docked+ribbon" } else { "fixed" };
        for (w, h_px) in [(1280.0, 720.0), (1366.0, 768.0), (1536.0, 864.0)] {
            let mut course = course_for_t2();
            if let Some(slide) = course.slide_mut("s1")
                && let Some(obj) = slide.objects.iter_mut().find(|o| o.id == "btn1")
            {
                obj.name = "Primary Button".to_owned();
            }
            let mut h = TestHarness::new_with_size(course, (w, h_px));
            if docked {
                h.editor
                    .set_layout_prefs(&crate::dock::LayoutPrefs::default());
                crate::dock::reveal(&mut h.editor, crate::dock::Panel::States);
            } else {
                h.editor.ui.bottom_tab = crate::BottomTab::States;
            }
            h.editor.selection.set_many(["btn1".to_owned()]);
            h.idle_frame();
            h.idle_frame();

            assert_states_header_reachable(&mut h, docked, w, h_px, "outside edit mode");

            // Enter Edit-State Mode via the header toggle and verify reachability again.
            let toggle_center = h
                .editor
                .ui
                .states
                .edit_toggle_rect
                .expect("edit_toggle_rect")
                .center();
            h.click_at(toggle_center);
            h.idle_frame();
            assert!(h.editor.ui.editing_state.is_some());

            assert_states_header_reachable(&mut h, docked, w, h_px, "inside edit mode");

            let win = h.screen_rect;
            let (done_editing_pos, done_editing_clip) = h
                .find_text_clipped("Done editing")
                .expect("Done editing in canvas banner");
            assert!(
                win.contains(done_editing_pos) && done_editing_clip.contains(done_editing_pos),
                "{w}x{h_px} {layout_label}: banner 'Done editing' at {done_editing_pos:?} must be visible inside {done_editing_clip:?} and {win:?}"
            );
            let banner_btn_rect = h
                .last_widgets
                .iter()
                .find(|n| {
                    n.role == egui::accesskit::Role::Button
                        && n.label.as_deref() == Some("Done editing")
                })
                .map(|n| n.bounds)
                .expect("Done editing Button widget node");
            assert!(
                banner_btn_rect.width() > 40.0
                    && banner_btn_rect.height() > 20.0
                    && win.contains_rect(banner_btn_rect),
                "{w}x{h_px} {layout_label}: banner 'Done editing' button {banner_btn_rect:?} must fit inside {win:?}"
            );
        }
    }

    // Also verify narrow docked layout at 1280x720 when initial_state == "hidden" ("Starts hidden" badge).
    let mut hidden_course = course_for_t2();
    if let Some(slide) = hidden_course.slide_mut("s1")
        && let Some(obj) = slide.objects.iter_mut().find(|o| o.id == "btn1")
    {
        obj.name = "Primary Button".to_owned();
        obj.initial_state = "hidden".to_owned();
    }
    let mut h = TestHarness::new_with_size(hidden_course, (1280.0, 720.0));
    h.editor
        .set_layout_prefs(&crate::dock::LayoutPrefs::default());
    crate::dock::reveal(&mut h.editor, crate::dock::Panel::States);
    h.editor.selection.set_many(["btn1".to_owned()]);
    h.idle_frame();
    h.idle_frame();
    let container = h
        .editor
        .ui
        .dock
        .rect(crate::dock::Panel::States)
        .expect("docked States rect for hidden initial_state");
    let toggle_rect = h
        .editor
        .ui
        .states
        .edit_toggle_rect
        .expect("edit_toggle_rect for hidden initial_state");
    let (badge_pos, badge_clip) = h
        .find_texts_clipped("Starts hidden")
        .into_iter()
        .find(|(pos, _)| container.contains(*pos))
        .expect("Starts hidden badge inside docked States panel");
    assert!(
        badge_clip.contains(badge_pos) && badge_pos.y > toggle_rect.max.y,
        "Starts hidden badge ({badge_pos:?}) should be visible below Row 1 ({toggle_rect:?}) in narrow docked mode"
    );
    let collapse_rect = h
        .last_widgets
        .iter()
        .find(|n| {
            n.role == egui::accesskit::Role::Button
                && n.label.as_deref() == Some("Collapse bottom panel")
                && container.contains_rect(n.bounds)
        })
        .map(|n| n.bounds)
        .expect("collapse button with hidden initial_state");
    let combo_rect = h
        .find_texts_clipped("hidden")
        .into_iter()
        .find(|(pos, _)| {
            container.contains(*pos) && pos.y >= toggle_rect.min.y && pos.y <= toggle_rect.max.y
        })
        .and_then(|(pos, _)| {
            h.last_widgets
                .iter()
                .find(|n| {
                    n.bounds.contains(pos)
                        && matches!(
                            n.role,
                            egui::accesskit::Role::ComboBox | egui::accesskit::Role::Button
                        )
                })
                .map(|n| n.bounds)
        })
        .expect("Initial combo rect with hidden initial_state");
    assert!(
        !combo_rect.intersects(collapse_rect) && container.contains_rect(combo_rect),
        "Initial combo ({combo_rect:?}) must not collide with collapse button ({collapse_rect:?})"
    );
}

fn m93_t4_course() -> Course {
    Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "c-m93-t4",
            "title": "M93 T4",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "objects": [
                        {
                            "id": "btn1",
                            "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 80.0 },
                            "kind": {
                                "type": "button",
                                "label": "Click",
                                "fill": "#1166CC"
                            },
                            "states": [
                                {
                                    "name": "hover",
                                    "fill": "#2277DD",
                                    "extras": [
                                        {
                                            "id": "ex1",
                                            "frame": { "x": 10.0, "y": 20.0, "w": 30.0, "h": 15.0 },
                                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" }
                                        }
                                    ]
                                }
                            ]
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid t4 course")
}

fn m93_t4_slide_to_screen(h: &mut TestHarness, x: f32, y: f32) -> egui::Pos2 {
    if h.editor.ui.last_slide_rect.is_none() {
        h.idle_frame();
    }
    let slide_rect = h.editor.ui.last_slide_rect.expect("slide_rect");
    let scale = slide_rect.width() / h.editor.session.course.slide_size.w as f32;
    egui::pos2(slide_rect.min.x + x * scale, slide_rect.min.y + y * scale)
}

#[test]
fn m93_t4_canvas_drag_move_custom_state_writes_state_frame_and_undoes() {
    let mut h = TestHarness::new(m93_t4_course());
    h.editor.enter_edit_state("s1", "btn1", "hover");
    h.idle_frame();
    h.idle_frame();

    let start = m93_t4_slide_to_screen(&mut h, 200.0, 140.0);
    let end = m93_t4_slide_to_screen(&mut h, 250.0, 170.0);
    h.drag_by(start, end - start, 6, egui::Modifiers::NONE);
    h.idle_frame();

    let obj = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.object("btn1"))
        .expect("btn1")
        .0;
    assert_eq!(obj.frame.x, 100.0);
    assert_eq!(obj.frame.y, 100.0);
    assert_eq!(obj.frame.w, 200.0);
    assert_eq!(obj.frame.h, 80.0);
    let hover = obj
        .states
        .iter()
        .find(|s| s.name == "hover")
        .expect("hover");
    let hover_frame = hover.frame.expect("hover.frame set after drag");
    assert_eq!(hover_frame.x, 150.0);
    assert_eq!(hover_frame.y, 130.0);
    assert_eq!(hover_frame.w, 200.0);
    assert_eq!(hover_frame.h, 80.0);

    assert!(h.editor.session.undo().is_ok());
    let obj = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.object("btn1"))
        .expect("btn1")
        .0;
    let hover = obj
        .states
        .iter()
        .find(|s| s.name == "hover")
        .expect("hover");
    assert_eq!(hover.frame, None, "one undo clears hover.frame");
}

#[test]
fn m93_t4_canvas_resize_handle_custom_state_writes_state_frame_and_undoes() {
    let mut h = TestHarness::new(m93_t4_course());
    h.editor.enter_edit_state("s1", "btn1", "hover");
    h.idle_frame();
    h.idle_frame();

    // Bottom-right corner of btn1 is (300, 180).
    let start = m93_t4_slide_to_screen(&mut h, 300.0, 180.0);
    let end = m93_t4_slide_to_screen(&mut h, 360.0, 220.0);
    h.drag_by(start, end - start, 6, egui::Modifiers::NONE);
    h.idle_frame();

    let obj = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.object("btn1"))
        .expect("btn1")
        .0;
    assert_eq!(obj.frame.w, 200.0);
    assert_eq!(obj.frame.h, 80.0);
    let hover = obj
        .states
        .iter()
        .find(|s| s.name == "hover")
        .expect("hover");
    let hover_frame = hover.frame.expect("hover.frame set after resize");
    assert_eq!(hover_frame.x, 100.0);
    assert_eq!(hover_frame.y, 100.0);
    assert_eq!(hover_frame.w, 260.0);
    assert_eq!(hover_frame.h, 120.0);

    assert!(h.editor.session.undo().is_ok());
    let obj = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.object("btn1"))
        .expect("btn1")
        .0;
    let hover = obj
        .states
        .iter()
        .find(|s| s.name == "hover")
        .expect("hover");
    assert_eq!(hover.frame, None, "one undo restores hover.frame");
}

#[test]
fn m93_t4_arrow_nudge_custom_state_vs_normal() {
    let mut h = TestHarness::new(m93_t4_course());
    h.editor.enter_edit_state("s1", "btn1", "hover");
    h.editor.nudge_selection(10.0, 5.0);

    let obj = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.object("btn1"))
        .expect("btn1")
        .0;
    assert_eq!(obj.frame.x, 100.0);
    assert_eq!(obj.frame.y, 100.0);
    let hover_frame = obj
        .states
        .iter()
        .find(|s| s.name == "hover")
        .and_then(|s| s.frame)
        .expect("hover.frame after nudge");
    assert_eq!(hover_frame.x, 110.0);
    assert_eq!(hover_frame.y, 105.0);

    assert!(h.editor.session.undo().is_ok());
    let obj = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.object("btn1"))
        .expect("btn1")
        .0;
    assert_eq!(
        obj.states
            .iter()
            .find(|s| s.name == "hover")
            .and_then(|s| s.frame),
        None
    );

    h.editor.enter_edit_state("s1", "btn1", "normal");
    h.editor.nudge_selection(10.0, 5.0);
    let obj = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.object("btn1"))
        .expect("btn1")
        .0;
    assert_eq!(obj.frame.x, 110.0);
    assert_eq!(obj.frame.y, 105.0);
    assert_eq!(
        obj.states
            .iter()
            .find(|s| s.name == "hover")
            .and_then(|s| s.frame),
        None
    );
}

#[test]
fn m93_t4_state_extra_geometry_tracks_state_frame_in_editor() {
    let mut course = m93_t4_course();
    let obj = &mut course.scenes[0].slides[0].objects[0];
    obj.states[0].frame = Some(coursecraft_course::Rect {
        x: 400.0,
        y: 250.0,
        w: 220.0,
        h: 90.0,
    });
    let extra = &obj.states[0].extras[0];
    let (world_rect, world_rot) = crate::canvas::state_extra_world_geometry(obj, "hover", extra);
    assert_eq!(world_rot, 0.0);
    assert_eq!(world_rect.min.x, 410.0);
    assert_eq!(world_rect.min.y, 270.0);
    assert_eq!(world_rect.width(), 30.0);
    assert_eq!(world_rect.height(), 15.0);

    let roundtrip = crate::canvas::world_to_extra_frame(obj, "hover", world_rect);
    assert_eq!(roundtrip.x, 10.0);
    assert_eq!(roundtrip.y, 20.0);
    assert_eq!(roundtrip.w, 30.0);
    assert_eq!(roundtrip.h, 15.0);
}

#[test]
fn m93_t4_canvas_resize_scaled_custom_state_divides_by_scale_and_keeps_anchor() {
    let mut course = m93_t4_course();
    let obj = &mut course.scenes[0].slides[0].objects[0];
    obj.frame = coursecraft_course::Rect {
        x: 400.0,
        y: 200.0,
        w: 200.0,
        h: 100.0,
    };
    obj.states[0].scale = Some(2.0);

    let mut h = TestHarness::new(course);
    assert!(
        h.editor.ui.snap_to_guides,
        "test requires default snap_to_guides: true"
    );
    h.editor.enter_edit_state("s1", "btn1", "hover");
    h.idle_frame();
    h.idle_frame();

    // At scale 2.0 around centre (500, 250), visual rect is [300..700, 150..350].
    // Dragging the visual bottom-right handle (700, 350) to (748, 350) yields
    // unscaled [412..636, 200..300], whose right edge (636) is within snap
    // threshold of the 1280px slide centre (640) and must not falsely snap.
    let start = m93_t4_slide_to_screen(&mut h, 700.0, 350.0);
    let end = m93_t4_slide_to_screen(&mut h, 748.0, 350.0);
    h.drag_by(start, end - start, 6, egui::Modifiers::NONE);
    h.idle_frame();

    let obj = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.object("btn1"))
        .expect("btn1")
        .0;
    assert_eq!(
        obj.frame,
        coursecraft_course::Rect {
            x: 400.0,
            y: 200.0,
            w: 200.0,
            h: 100.0,
        }
    );
    let hover = obj
        .states
        .iter()
        .find(|s| s.name == "hover")
        .expect("hover");
    assert_eq!(
        hover.frame,
        Some(coursecraft_course::Rect {
            x: 412.0,
            y: 200.0,
            w: 224.0,
            h: 100.0,
        }),
        "scaled custom-state resize should divide by scale and preserve anchored left edge (300.0)"
    );

    assert!(h.editor.session.undo().is_ok());
    let obj = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.object("btn1"))
        .expect("btn1")
        .0;
    let hover = obj
        .states
        .iter()
        .find(|s| s.name == "hover")
        .expect("hover");
    assert_eq!(hover.frame, None, "one undo restores hover.frame");
}

#[test]
fn m93_t4_canvas_linked_spotlight_cannot_drag_or_resize_custom_state() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "c-m93-t4-spot",
            "title": "M93 T4 Spotlight",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "objects": [
                        {
                            "id": "btn1",
                            "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 80.0 },
                            "kind": { "type": "button", "label": "Target", "fill": "#1166CC" }
                        },
                        {
                            "id": "sp1",
                            "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 80.0 },
                            "kind": { "type": "spotlight", "targets": ["btn1"], "padding": 10.0 },
                            "states": [
                                { "name": "hover", "opacity": 0.7 }
                            ]
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid linked spotlight course");

    let mut h = TestHarness::new(course);
    h.editor.enter_edit_state("s1", "sp1", "hover");
    h.idle_frame();
    h.idle_frame();

    let has_spotlight = {
        let slide = h.editor.session.course.slide("s1").expect("s1");
        let items = coursecraft_render::compose_authoring(&h.editor.session.course, slide, None);
        items.iter().any(|it| {
            matches!(
                &it.visual,
                coursecraft_render::Visual::Spotlight { object, .. } if object == "sp1"
            )
        })
    };
    assert!(has_spotlight, "linked spotlight should compose on slide");

    // Drag over the spotlight's frame body centre (200, 140) and bottom-right corner (300, 180).
    let body_start = m93_t4_slide_to_screen(&mut h, 200.0, 140.0);
    let body_end = m93_t4_slide_to_screen(&mut h, 260.0, 180.0);
    h.drag_by(body_start, body_end - body_start, 6, egui::Modifiers::NONE);
    h.idle_frame();

    let corner_start = m93_t4_slide_to_screen(&mut h, 300.0, 180.0);
    let corner_end = m93_t4_slide_to_screen(&mut h, 360.0, 220.0);
    h.drag_by(
        corner_start,
        corner_end - corner_start,
        6,
        egui::Modifiers::NONE,
    );
    h.idle_frame();

    let sp = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.object("sp1"))
        .expect("sp1")
        .0;
    let hover = sp.states.iter().find(|s| s.name == "hover").expect("hover");
    assert_eq!(
        hover.frame, None,
        "linked spotlight must not allow dragging or resizing its custom state frame"
    );
    assert_eq!(
        hover.rotation, None,
        "linked spotlight must not allow rotating its custom state"
    );
}

#[test]
fn m93_t4_size_panel_shows_and_edits_state_frame_and_normal_edits_base() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "c-m93-t4-size-panel",
            "title": "M93 T4 Size Panel",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "objects": [{
                        "id": "btn1",
                        "frame": { "x": 100.0, "y": 120.0, "w": 200.0, "h": 80.0 },
                        "kind": { "type": "button", "label": "Click", "fill": "#1166CC" },
                        "states": [
                            {
                                "name": "hover",
                                "frame": { "x": 150.0, "y": 160.0, "w": 260.0, "h": 110.0 }
                            }
                        ]
                    }]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let mut h = TestHarness::new(course);
    h.editor.set_layout_prefs(&crate::dock::LayoutPrefs {
        ribbon: true,
        docked: true,
        workspace: None,
        collapsed: crate::dock::CollapsedEdges::default(),
        quick_access: Vec::new(),
        ..crate::dock::LayoutPrefs::default()
    });
    h.editor.selection.set_many(["btn1".to_owned()]);
    h.editor.enter_edit_state("s1", "btn1", "hover");
    h.inspectors_take_the_right_column();
    crate::panels::open_at(
        &mut h.editor,
        crate::dock::Panel::Properties,
        Some(crate::panels::Section::ObjectSize),
    );
    h.idle_frame();
    h.idle_frame();
    h.scroll_right_panel_to("Position").expect("Position row");

    let panel_rect = h
        .editor
        .ui
        .dock
        .rect(crate::dock::Panel::Properties)
        .expect("Properties panel drawn");
    let width_pos = h
        .find_text_containing("260")
        .filter(|p| panel_rect.contains(*p))
        .expect("hover width 260 shown in Properties");
    assert!(
        h.find_text_containing("150")
            .is_some_and(|p| panel_rect.contains(p)),
        "hover x 150 shown in Properties"
    );

    h.set_field(width_pos, "310");
    h.idle_frame();

    let obj = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.object("btn1"))
        .expect("btn1")
        .0;
    assert_eq!(
        obj.frame,
        coursecraft_course::Rect {
            x: 100.0,
            y: 120.0,
            w: 200.0,
            h: 80.0,
        },
        "base frame must stay unchanged when editing hover in Size panel"
    );
    assert_eq!(
        state_of(&h, "btn1", "hover").frame,
        Some(coursecraft_course::Rect {
            x: 150.0,
            y: 160.0,
            w: 310.0,
            h: 110.0,
        })
    );

    assert!(h.editor.session.undo().is_ok());
    assert_eq!(
        state_of(&h, "btn1", "hover").frame,
        Some(coursecraft_course::Rect {
            x: 150.0,
            y: 160.0,
            w: 260.0,
            h: 110.0,
        }),
        "one undo restores hover.frame"
    );

    // Switching to Normal shows and edits the base object frame.
    h.editor.enter_edit_state("s1", "btn1", "normal");
    h.idle_frame();
    h.idle_frame();
    h.scroll_right_panel_to("Position").expect("Position row");

    let normal_width_pos = h
        .find_text_containing("200")
        .filter(|p| panel_rect.contains(*p))
        .expect("normal width 200 shown in Properties");
    h.set_field(normal_width_pos, "240");
    h.idle_frame();

    let obj_after = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.object("btn1"))
        .expect("btn1")
        .0;
    assert_eq!(obj_after.frame.w, 240.0);
    // Normal widened by 20%, so the hover offset and width grow by 20% too.
    assert_eq!(
        state_of(&h, "btn1", "hover").frame,
        Some(coursecraft_course::Rect {
            x: 160.0,
            y: 160.0,
            w: 312.0,
            h: 110.0,
        })
    );
}

#[test]
fn m93_t4_state_menu_reset_size_and_position_clears_state_frame() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "c-m93-t4-menu-reset",
            "title": "M93 T4 Menu Reset",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "objects": [{
                        "id": "btn1",
                        "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 80.0 },
                        "kind": { "type": "button", "label": "Click", "fill": "#1166CC" },
                        "states": [
                            {
                                "name": "hover",
                                "frame": { "x": 140.0, "y": 150.0, "w": 250.0, "h": 100.0 }
                            }
                        ]
                    }]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let mut h = TestHarness::new(course);
    h.editor.set_layout_prefs(&crate::dock::LayoutPrefs {
        ribbon: true,
        docked: true,
        workspace: None,
        collapsed: crate::dock::CollapsedEdges::default(),
        quick_access: Vec::new(),
        ..crate::dock::LayoutPrefs::default()
    });
    h.editor.selection.set_many(["btn1".to_owned()]);
    h.editor.ui.bottom_tab = crate::BottomTab::States;
    h.idle_frame();
    h.idle_frame();

    let hover_card = *h
        .editor
        .ui
        .states
        .state_row_rects
        .get("hover")
        .expect("hover card rect");
    let menu_pos = egui::pos2(hover_card.max.x - 18.0, hover_card.max.y - 16.0);
    h.click_at(menu_pos);
    h.idle_frame();

    let reset_pos = h
        .find_texts("Reset size and position")
        .into_iter()
        .min_by(|a, b| {
            a.distance(menu_pos)
                .partial_cmp(&b.distance(menu_pos))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .expect("Reset size and position menu item");
    h.click_at(reset_pos);
    h.idle_frame();

    assert_eq!(state_of(&h, "btn1", "hover").frame, None);

    // Re-open the menu: the item is now disabled and clicking it does not push an undo step.
    let undo_before = h.editor.session.undo_len();
    h.click_at(menu_pos);
    h.idle_frame();
    let reset_pos_disabled = h
        .find_texts("Reset size and position")
        .into_iter()
        .min_by(|a, b| {
            a.distance(menu_pos)
                .partial_cmp(&b.distance(menu_pos))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .expect("disabled Reset size and position menu item");
    h.click_at(reset_pos_disabled);
    h.idle_frame();
    assert_eq!(h.editor.session.undo_len(), undo_before);

    // Undo restores the state's frame override.
    assert!(h.editor.session.undo().is_ok());
    assert_eq!(
        state_of(&h, "btn1", "hover").frame,
        Some(coursecraft_course::Rect {
            x: 140.0,
            y: 150.0,
            w: 250.0,
            h: 100.0,
        })
    );
}

#[test]
fn m93_t4_preview_and_canvas_agree_on_state_frame_and_text_formatting() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "c-m93-t4-preview-parity",
            "title": "M93 T4 Preview Parity",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "objects": [{
                        "id": "btn1",
                        "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 80.0 },
                        "kind": { "type": "button", "label": "Normal", "fill": "#1166CC" },
                        "states": [
                            {
                                "name": "hover",
                                "frame": { "x": 180.0, "y": 140.0, "w": 280.0, "h": 120.0 },
                                "text": "Hover Bold",
                                "runs": [{ "text": "Hover Bold", "bold": true }]
                            }
                        ]
                    }]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let mut h = TestHarness::new(course);
    h.editor.set_layout_prefs(&crate::dock::LayoutPrefs {
        ribbon: true,
        docked: true,
        workspace: None,
        collapsed: crate::dock::CollapsedEdges::default(),
        quick_access: Vec::new(),
        ..crate::dock::LayoutPrefs::default()
    });
    h.editor.selection.set_many(["btn1".to_owned()]);
    h.editor.ui.preview_state = Some("hover".to_owned());
    h.idle_frame();

    // 1. Canvas authoring composition for hover state (matching canvas/mod.rs).
    let canvas_items = {
        let obj = h
            .editor
            .session
            .course
            .slide("s1")
            .and_then(|s| s.object("btn1"))
            .expect("btn1")
            .0;
        coursecraft_render::compose_object_items(
            obj,
            "hover",
            Some(&h.editor.session.course.theme),
            None,
        )
    };
    let canvas_btn = canvas_items
        .iter()
        .find(|it| matches!(&it.hit, coursecraft_render::Hit::Object(id) if id == "btn1"))
        .expect("canvas btn1");

    // 2. Direct render compose_with_pointer for hover state.
    let pointer_items = {
        let player = coursecraft_logic::Player::new(&h.editor.session.course).expect("player");
        coursecraft_render::compose_with_pointer(&player, Some("btn1"), None)
    };
    let pointer_btn = pointer_items
        .iter()
        .find(|it| matches!(&it.hit, coursecraft_render::Hit::Object(id) if id == "btn1"))
        .expect("pointer btn1");

    // 3. In-editor Preview: open Preview and hover over btn1 to trigger its hover state.
    h.editor.open_preview();
    h.idle_frame();
    h.idle_frame();

    let btn_label_pos = h
        .find_text("Normal")
        .expect("btn1 label visible in Preview");
    h.hover_at(btn_label_pos);
    h.idle_frame();
    h.idle_frame();

    let preview = h.editor.preview.as_ref().expect("preview open");
    let preview_btn = preview
        .view
        .last_items()
        .iter()
        .find(|it| matches!(&it.hit, coursecraft_render::Hit::Object(id) if id == "btn1"))
        .expect("preview btn1");

    let expected_rect =
        egui::Rect::from_min_size(egui::pos2(180.0, 140.0), egui::vec2(280.0, 120.0));
    assert_eq!(canvas_btn.rect, expected_rect);
    assert_eq!(pointer_btn.rect, expected_rect);
    assert_eq!(preview_btn.rect, expected_rect);

    let extract_bold_text = |item: &coursecraft_render::DrawItem| match &item.visual {
        coursecraft_render::Visual::Button { label, runs, .. } => (
            label.clone(),
            runs.iter()
                .map(|r| (r.text.clone(), r.bold))
                .collect::<Vec<_>>(),
        ),
        other => panic!("expected Button visual, got {other:?}"),
    };
    let (c_text, c_runs) = extract_bold_text(canvas_btn);
    let (p_text, p_runs) = extract_bold_text(pointer_btn);
    let (v_text, v_runs) = extract_bold_text(preview_btn);
    assert_eq!(c_text, "Hover Bold");
    assert_eq!(p_text, "Hover Bold");
    assert_eq!(v_text, "Hover Bold");
    assert_eq!(c_runs, vec![("Hover Bold".to_owned(), true)]);
    assert_eq!(p_runs, c_runs);
    assert_eq!(v_runs, c_runs);
}

#[test]
fn m93_states_inline_edit_uses_hover_position_and_wrap_width() {
    let mut course = course_for_t1();
    let object = &mut course.scenes[0].slides[0].objects[0];
    object.frame = coursecraft_course::Rect {
        x: 100.0,
        y: 100.0,
        w: 300.0,
        h: 60.0,
    };
    object.states[0].frame = Some(coursecraft_course::Rect {
        x: 600.0,
        y: 400.0,
        w: 150.0,
        h: 60.0,
    });
    let mut h = TestHarness::new(course);
    enter_state(&mut h, "txt-whole", "hover");
    crate::canvas::start_inline_edit(&mut h.editor, "txt-whole");
    let edit = h.editor.ui.inline_edit.as_ref().unwrap();
    let object = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object("txt-whole")
        .unwrap()
        .0;
    assert_eq!(
        crate::canvas::inline_edit_slide_rect(object, edit),
        Some(egui::Rect::from_min_size(
            egui::pos2(600.0, 400.0),
            egui::vec2(150.0, 60.0)
        ))
    );
}
