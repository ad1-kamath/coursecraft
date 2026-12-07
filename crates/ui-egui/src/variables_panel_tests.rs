//! Variables panel: course and built-in views, search, rename, uses.

use crate::test_harness::TestHarness;
use crate::variables::VariablesView;
use coursecraft_course::{Action, Course, Event, Trigger, Value, VarOp};
use egui::{Key, Modifiers};

/// A blank course with number variable `score_total`, used by one trigger and
/// by `%score_total%` in the scene title, and an unused `spare`.
fn course() -> Course {
    let mut s = coursecraft_engine::Session::blank("Vars");
    s.execute(
        "variable.add",
        &serde_json::json!({ "name": "score_total", "value": 3 }),
    )
    .unwrap();
    s.execute(
        "variable.add",
        &serde_json::json!({ "name": "spare", "value": true }),
    )
    .unwrap();
    let mut c = s.course;
    c.slide_mut("slide1").unwrap().triggers.push(Trigger {
        action: Action::SetVariable {
            variable: "score_total".into(),
            op: VarOp::Add,
            value: Some(Value::Number(1.0).into()),
        },
        when: Event::TimelineStarts { layer: None },
        condition: None,
        disabled: false,
    });
    c.scenes[0].title = "Total %score_total%".into();
    c
}

fn harness() -> TestHarness {
    let mut h = TestHarness::new_with_size(course(), (1400.0, 900.0));
    h.editor.ui.bottom_tab = crate::BottomTab::Variables;
    h.idle_frame();
    h
}

#[test]
fn uses_are_counted_from_fields_and_text() {
    let h = harness();
    let state = &h.editor.ui.variables;
    assert_eq!(state.uses.get("score_total"), Some(&2));
    assert_eq!(state.field_uses.get("score_total"), Some(&1));
    assert_eq!(state.uses.get("spare"), None);
}

#[test]
fn built_in_view_lists_groups_and_search_filters_both_views() {
    let mut h = harness();
    assert!(h.find_text("Course (2)").is_some());
    let builtin_tab = h.find_text("Built-in (41)").expect("Built-in tab");
    h.click_at(builtin_tab);
    h.idle_frame();
    assert_eq!(h.editor.ui.variables.view, VariablesView::Builtin);
    assert!(h.find_text("Course.Title").is_some());

    h.editor.ui.variables.search = "question.".into();
    h.idle_frame();
    assert!(h.find_text("Question.Correct").is_some());

    h.editor.ui.variables.search = "menu.".into();
    h.idle_frame();
    assert!(h.find_text("Menu.SlideNumber").is_some());
    assert!(h.find_text("Course.Title").is_none());

    h.editor.ui.variables.view = VariablesView::Course;
    h.editor.ui.variables.search = "spa".into();
    h.idle_frame();
    assert!(h.find_text("spare").is_some());
    assert!(h.find_text("score_total").is_none());
}

#[test]
fn double_click_renames_the_variable_everywhere() {
    let mut h = harness();
    let name = h.find_text("score_total").expect("name cell");
    h.double_click_at(name);
    h.idle_frame();
    assert!(h.editor.ui.variables.renaming.is_some());
    h.press(Key::A, Modifiers::COMMAND);
    h.type_text("points");
    h.press(Key::Enter, Modifiers::NONE);
    h.idle_frame();
    let c = &h.editor.session.course;
    assert!(c.variable("points").is_some(), "{:?}", c.variables);
    assert_eq!(c.scenes[0].title, "Total %points%");
    assert!(matches!(
        &c.slide("slide1").unwrap().triggers[0].action,
        Action::SetVariable { variable, .. } if variable == "points"
    ));
}

#[test]
fn delete_is_refused_with_a_reason_while_triggers_use_it() {
    let mut h = harness();
    let trash = h.find_icon(coursecraft_render::Icon::Trash).expect("trash");
    let tip = h.probe_tooltip(trash).unwrap_or_default();
    assert!(tip.contains("remove those uses first"), "{tip}");
    h.click_at(trash);
    h.idle_frame();
    assert!(h.editor.session.course.variable("score_total").is_some());
}

#[test]
fn slide_masters_offer_course_and_built_in_variables() {
    let mut h = harness();
    h.editor
        .run("master.add", serde_json::json!({ "title": "Brand" }))
        .expect("master added");
    h.editor.enter_master_view();
    h.idle_frame();
    let tab = h
        .find_text("Variables")
        .expect("the Variables tab stays on slide masters");
    h.click_at(tab);
    h.idle_frame();
    assert_eq!(h.editor.ui.bottom_tab, crate::BottomTab::Variables);
    assert!(
        crate::timeline::bottom_tab_unavailable(&h.editor, crate::BottomTab::Variables).is_none()
    );
    // Master triggers set course variables, so the Course view lists them on a master.
    assert_eq!(h.editor.ui.variables.view, VariablesView::Course);
    assert!(h.find_text("spare").is_some());
    assert!(
        h.find_text_containing("Slide masters use built-in variables only")
            .is_none()
    );
    let builtin = h.find_text_containing("Built-in (").expect("built-in view");
    h.click_at(builtin);
    h.idle_frame();
    assert_eq!(h.editor.ui.variables.view, VariablesView::Builtin);
    assert!(h.find_text("Course.Title").is_some());
}
