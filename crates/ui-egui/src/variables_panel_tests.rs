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

fn course_with_long_name() -> Course {
    let mut c = course();
    let mut s = coursecraft_engine::Session::new(c);
    s.execute(
        "variable.add",
        &serde_json::json!({
            "name": "very_long_variable_name_exceeding_40_chars",
            "value": "hello"
        }),
    )
    .unwrap();
    c = s.course;
    c
}

#[test]
fn m91_t5_variables_delete_stays_visible_on_laptop_sizes() {
    for size in [(1280.0, 720.0), (1366.0, 768.0), (1536.0, 864.0)] {
        let mut h = TestHarness::new_with_size(course_with_long_name(), size);
        h.editor.ui.dock.enabled = true;
        h.editor.ui.ribbon.visible = true;
        crate::panels::open_at(&mut h.editor, crate::dock::Panel::Variables, None);
        for _ in 0..4 {
            h.idle_frame();
        }
        let panel = h
            .editor
            .ui
            .dock
            .rect(crate::dock::Panel::Variables)
            .expect("Variables panel shown");
        let trash_cp = coursecraft_render::Icon::Trash.codepoint().to_string();
        let dots_cp = coursecraft_render::Icon::DotsThree.codepoint().to_string();
        let trash_hits: Vec<_> = h
            .find_texts_clipped(&trash_cp)
            .into_iter()
            .filter(|(pos, _)| panel.contains(*pos))
            .collect();
        let dots_hits: Vec<_> = h
            .find_texts_clipped(&dots_cp)
            .into_iter()
            .filter(|(pos, _)| panel.contains(*pos))
            .collect();
        let hits = if !trash_hits.is_empty() {
            trash_hits
        } else {
            dots_hits
        };
        assert!(
            !hits.is_empty(),
            "expected at least one row action control inside Variables panel at {size:?}"
        );
        for (pos, clip) in hits {
            assert!(
                panel.contains(pos) && clip.contains(pos),
                "action control at {pos:?} outside panel {panel:?} / clip {clip:?} at {size:?}"
            );
        }
    }
}

#[test]
fn m91_t5_narrow_variables_panel_uses_overflow_menu_with_all_actions() {
    // Below the full-actions threshold (< 508px), the table collapses row actions into
    // a single "⋯" overflow menu at the right edge of each row.
    let mut h = TestHarness::new_with_size(course_with_long_name(), (1260.0, 720.0));
    h.editor.ui.dock.enabled = true;
    h.editor.ui.ribbon.visible = true;
    crate::panels::open_at(&mut h.editor, crate::dock::Panel::Variables, None);
    for _ in 0..4 {
        h.idle_frame();
    }
    let panel = h
        .editor
        .ui
        .dock
        .rect(crate::dock::Panel::Variables)
        .expect("Variables panel shown");
    let score_pos = h.find_text("score_total").expect("score_total row");
    let dots_cp = coursecraft_render::Icon::DotsThree.codepoint().to_string();
    let trash_cp = coursecraft_render::Icon::Trash.codepoint().to_string();
    let dots: Vec<_> = h
        .find_texts_clipped(&dots_cp)
        .into_iter()
        .filter(|(pos, _)| panel.contains(*pos) && (pos.y - score_pos.y).abs() < 20.0)
        .collect();
    assert!(
        !dots.is_empty(),
        "expected overflow button on score_total row (y={}, panel={panel:?})",
        score_pos.y
    );
    assert!(
        h.find_texts_clipped(&trash_cp)
            .into_iter()
            .all(|(pos, _)| !panel.contains(pos)),
        "narrow panel should collapse row actions into overflow menu"
    );
    for &(pos, clip) in &dots {
        assert!(
            clip.contains(pos),
            "overflow button {pos:?} clipped outside {clip:?}"
        );
    }

    // First row is `score_total` (in use by a trigger): Delete variable must be disabled.
    h.click_at(dots[0].0);
    h.idle_frame();
    assert!(h.find_text("Duplicate variable").is_some());
    assert!(h.find_text("Copy reference").is_some());
    let del_pos = h
        .find_text("Delete variable")
        .expect("Delete variable in overflow menu");
    h.click_at(del_pos);
    h.idle_frame();
    assert!(
        h.editor.session.course.variable("score_total").is_some(),
        "in-use variable must not be deleted"
    );

    // Unused variable as first row: clicking Delete variable in "⋯" deletes it.
    let mut s = coursecraft_engine::Session::blank("VarsUnused");
    s.execute(
        "variable.add",
        &serde_json::json!({ "name": "spare", "value": true }),
    )
    .unwrap();
    let mut h2 = TestHarness::new_with_size(s.course, (1260.0, 720.0));
    h2.editor.ui.dock.enabled = true;
    h2.editor.ui.ribbon.visible = true;
    crate::panels::open_at(&mut h2.editor, crate::dock::Panel::Variables, None);
    for _ in 0..4 {
        h2.idle_frame();
    }
    let panel2 = h2
        .editor
        .ui
        .dock
        .rect(crate::dock::Panel::Variables)
        .expect("Variables panel shown");
    let spare_pos = h2.find_text("spare").expect("spare row");
    let dots2: Vec<_> = h2
        .find_texts_clipped(&dots_cp)
        .into_iter()
        .filter(|(pos, _)| panel2.contains(*pos) && (pos.y - spare_pos.y).abs() < 20.0)
        .collect();
    assert_eq!(dots2.len(), 1);
    h2.click_at(dots2[0].0);
    h2.idle_frame();
    let del_pos2 = h2
        .find_text("Delete variable")
        .expect("Delete variable in overflow menu");
    h2.click_at(del_pos2);
    h2.idle_frame();
    assert!(
        h2.editor.session.course.variable("spare").is_none(),
        "unused variable should be deleted from overflow menu"
    );
}

#[test]
fn m91_t5_builtin_variables_table_fits_on_laptop_sizes() {
    for size in [(1280.0, 720.0), (1366.0, 768.0), (1536.0, 864.0)] {
        let mut h = TestHarness::new_with_size(course(), size);
        h.editor.ui.dock.enabled = true;
        h.editor.ui.ribbon.visible = true;
        h.editor.ui.variables.view = VariablesView::Builtin;
        crate::panels::open_at(&mut h.editor, crate::dock::Panel::Variables, None);
        for _ in 0..4 {
            h.idle_frame();
        }
        let panel = h
            .editor
            .ui
            .dock
            .rect(crate::dock::Panel::Variables)
            .expect("Variables panel shown");
        let copy_cp = coursecraft_render::Icon::BracketsCurly
            .codepoint()
            .to_string();
        let hits = h.find_texts_clipped(&copy_cp);
        assert!(
            !hits.is_empty(),
            "expected built-in copy-reference buttons at {size:?}"
        );
        for (pos, clip) in hits {
            assert!(
                panel.contains(pos) && clip.contains(pos),
                "built-in copy button at {pos:?} outside panel {panel:?} / clip {clip:?} at {size:?}"
            );
        }
    }
}
