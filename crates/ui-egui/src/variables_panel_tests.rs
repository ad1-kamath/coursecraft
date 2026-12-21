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

/// The default layout (no layout helper): Variables opened beside Triggers in the
/// right column, at `size`.
fn default_layout_harness(size: (f32, f32)) -> (TestHarness, egui::Rect) {
    let mut h = TestHarness::new_with_size(course(), size);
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
    (h, panel)
}

/// The ⋯ button of the row named `name`, which must be in view inside `panel`.
fn row_menu_button(h: &mut TestHarness, panel: egui::Rect, name: &str) -> egui::Pos2 {
    let row = h.find_text(name).expect("variable row");
    assert!(panel.contains(row), "row {name} in view: {row:?} {panel:?}");
    let dots = coursecraft_render::Icon::DotsThree.codepoint().to_string();
    h.find_texts_clipped(&dots)
        .into_iter()
        .find(|(pos, clip)| {
            panel.contains(*pos) && panel.contains(clip.center()) && (pos.y - row.y).abs() < 20.0
        })
        .map(|(pos, _)| pos)
        .expect("the ⋯ menu is visible on the row")
}

#[test]
fn delete_is_refused_with_a_reason_while_triggers_use_it() {
    let (mut h, panel) = default_layout_harness((1400.0, 900.0));
    let more = row_menu_button(&mut h, panel, "score_total");
    h.click_at(more);
    h.idle_frame();
    let delete = h.find_text("Delete variable").expect("Delete in the menu");
    // The menu item's reason shows once the pointer has rested on it.
    h.hover_at(delete);
    h.idle_frame();
    let tip = h.probe_tooltip(delete).unwrap_or_default();
    assert!(tip.contains("remove those uses first"), "{tip}");
    h.click_at(delete);
    h.idle_frame();
    assert!(h.editor.session.course.variable("score_total").is_some());
}

#[test]
fn default_layout_row_actions_stay_reachable_in_the_overflow_menu() {
    for size in [(1280.0, 720.0), (1536.0, 864.0)] {
        let (mut h, panel) = default_layout_harness(size);
        assert!(
            panel.width() < 340.0,
            "the default 320 px column: {panel:?}"
        );
        // The panel is short at the default layout: later rows scroll into view.
        for name in ["score_total", "spare"] {
            if name == "spare" && h.find_text(name).is_none_or(|row| !panel.contains(row)) {
                continue;
            }
            let more = row_menu_button(&mut h, panel, name);
            h.click_at(more);
            h.idle_frame();
            for label in ["Duplicate variable", "Copy reference", "Delete variable"] {
                assert!(
                    h.find_text(label).is_some(),
                    "{label} for {name} at {size:?}"
                );
            }
            h.editor.ui.dock.forwarded.clear();
            h.click_at(egui::pos2(panel.min.x + 4.0, panel.min.y + 4.0));
            h.idle_frame();
        }
    }
}

#[test]
fn default_layout_builtin_copy_buttons_stay_reachable() {
    for size in [(1280.0, 720.0), (1536.0, 864.0)] {
        let (mut h, panel) = default_layout_harness(size);
        let builtin = h.find_text_containing("Built-in (").expect("built-in view");
        h.click_at(builtin);
        for _ in 0..3 {
            h.idle_frame();
        }
        let cp = coursecraft_render::Icon::BracketsCurly
            .codepoint()
            .to_string();
        let visible = h
            .find_texts_clipped(&cp)
            .into_iter()
            .filter(|(pos, clip)| panel.contains(*pos) && panel.contains(clip.center()))
            .count();
        assert!(visible > 0, "a copy button is in view at {size:?}");
    }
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

/// Course with the 40-character variable first so it is guaranteed above the vertical
/// fold even on short 720p panels without scrolling.
fn course_with_long_name_first() -> Course {
    let mut s = coursecraft_engine::Session::blank("VarsLongFirst");
    s.execute(
        "variable.add",
        &serde_json::json!({
            "name": "very_long_variable_name_exceeding_40_chars",
            "value": "hello"
        }),
    )
    .unwrap();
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
    for _ in 0..2 {
        c.slide_mut("slide1").unwrap().triggers.push(Trigger {
            action: Action::SetVariable {
                variable: "very_long_variable_name_exceeding_40_chars".into(),
                op: VarOp::Assign,
                value: Some(Value::Text("world".into()).into()),
            },
            when: Event::TimelineStarts { layer: None },
            condition: None,
            disabled: false,
        });
    }
    c
}

fn assert_compact_button_inside(pos: egui::Pos2, clip: egui::Rect, panel: egui::Rect, label: &str) {
    let half = coursecraft_render::CONTROL_COMPACT * 0.5;
    let left = pos.x - half;
    let right = pos.x + half;
    assert!(
        panel.contains(pos)
            && clip.contains(pos)
            && left >= panel.left() - 0.5
            && right <= panel.right() + 0.5
            && left >= clip.left() - 0.5
            && right <= clip.right() + 0.5,
        "{label} at {pos:?} (x span {left:.1}..={right:.1}) overflows panel {panel:?} / clip {clip:?}"
    );
}

#[test]
fn m91_t5_variables_delete_stays_visible_on_laptop_sizes() {
    let pencil_cp = coursecraft_render::Icon::PencilSimple
        .codepoint()
        .to_string();
    let trash_cp = coursecraft_render::Icon::Trash.codepoint().to_string();
    let copy_cp = coursecraft_render::Icon::Copy.codepoint().to_string();
    let ref_cp = coursecraft_render::Icon::BracketsCurly
        .codepoint()
        .to_string();
    let dots_cp = coursecraft_render::Icon::DotsThree.codepoint().to_string();
    let half = coursecraft_render::CONTROL_COMPACT * 0.5;

    for size in [(1280.0, 720.0), (1366.0, 768.0), (1536.0, 864.0)] {
        let mut h = TestHarness::new_with_size(course_with_long_name_first(), size);
        h.editor.ui.dock.enabled = true;
        h.editor.ui.ribbon.visible = true;
        h.widen_right_column();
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

        // Every rendered Course variable row draws one rename pencil in column 0.
        let rendered_rows: Vec<_> = h
            .find_texts_clipped(&pencil_cp)
            .into_iter()
            .filter(|(pos, clip)| panel.contains(*pos) && clip.contains(*pos))
            .collect();
        assert!(
            !rendered_rows.is_empty(),
            "expected at least 1 rendered variable row at {size:?}"
        );
        let long_pos = h
            .find_text_containing("very_long_")
            .expect("40-character variable row should be rendered above the fold");
        assert!(
            panel.contains(long_pos)
                && rendered_rows
                    .iter()
                    .any(|(row_pos, _)| (row_pos.y - long_pos.y).abs() < 12.0),
            "40-char variable at {long_pos:?} not matched among rendered rows in {panel:?} at {size:?}"
        );

        // Select icons whose clip rect belongs to the Variables panel and whose y is on a
        // rendered row (never pre-filtering on `pos.x`), so any button overflowing past
        // `panel.right()` is still captured and caught below — and any button pushed fully
        // outside the clip fails `hits.len() == rendered_rows.len()`.
        let on_rendered_row = |(pos, clip): &(egui::Pos2, egui::Rect)| {
            panel.contains(clip.center())
                && rendered_rows
                    .iter()
                    .any(|(row_pos, _)| (pos.y - row_pos.y).abs() < 12.0)
        };
        let trash_hits: Vec<_> = h
            .find_texts_clipped(&trash_cp)
            .into_iter()
            .filter(on_rendered_row)
            .collect();
        let dots_hits: Vec<_> = h
            .find_texts_clipped(&dots_cp)
            .into_iter()
            .filter(on_rendered_row)
            .collect();
        let compact = trash_hits.is_empty();
        let hits = if compact { &dots_hits } else { &trash_hits };
        assert_eq!(
            hits.len(),
            rendered_rows.len(),
            "every rendered row must have an action control at {size:?} (panel={panel:?})"
        );

        for (row_pos, _) in &rendered_rows {
            let matching: Vec<_> = hits
                .iter()
                .copied()
                .filter(|(pos, _)| (pos.y - row_pos.y).abs() < 12.0)
                .collect();
            assert_eq!(
                matching.len(),
                1,
                "expected 1 action control on row y={} at {size:?}, got {}",
                row_pos.y,
                matching.len()
            );
            let (pos, clip) = matching[0];
            assert_compact_button_inside(pos, clip, panel, "row action control");
        }

        if compact {
            // Clicking "⋯" must expose Delete variable inside the window and its clip rect.
            h.click_at(dots_hits[0].0);
            h.idle_frame();
            let (del_pos, del_clip) = h
                .find_text_clipped("Delete variable")
                .expect("Delete variable in overflow menu");
            assert!(
                h.screen_rect.contains(del_pos) && del_clip.contains(del_pos),
                "Delete variable at {del_pos:?} outside screen {:?} / clip {del_clip:?} at {size:?}",
                h.screen_rect
            );
        } else {
            // In full-actions mode, all three action buttons fit within COURSE_ACTIONS_FULL_WIDTH
            // inside panel/clip and stay strictly to the right of the Uses column.
            let copy_hits: Vec<_> = h
                .find_texts_clipped(&copy_cp)
                .into_iter()
                .filter(on_rendered_row)
                .collect();
            let ref_hits: Vec<_> = h
                .find_texts_clipped(&ref_cp)
                .into_iter()
                .filter(on_rendered_row)
                .collect();
            assert_eq!(copy_hits.len(), rendered_rows.len());
            assert_eq!(ref_hits.len(), rendered_rows.len());
            let uses_pos = h
                .find_texts_clipped("2")
                .into_iter()
                .find(|(pos, clip)| {
                    panel.contains(clip.center()) && (pos.y - long_pos.y).abs() < 12.0
                })
                .map(|(pos, _)| pos)
                .expect("Uses count '2' on 40-char variable row");
            for (row_pos, _) in &rendered_rows {
                let (trash_pos, trash_clip) = trash_hits
                    .iter()
                    .copied()
                    .find(|(pos, _)| (pos.y - row_pos.y).abs() < 12.0)
                    .expect("trash icon on row");
                let (ref_pos, ref_clip) = ref_hits
                    .iter()
                    .copied()
                    .find(|(pos, _)| (pos.y - row_pos.y).abs() < 12.0)
                    .expect("copy-reference icon on row");
                let (copy_pos, copy_clip) = copy_hits
                    .iter()
                    .copied()
                    .find(|(pos, _)| (pos.y - row_pos.y).abs() < 12.0)
                    .expect("duplicate icon on row");
                assert_compact_button_inside(trash_pos, trash_clip, panel, "trash button");
                assert_compact_button_inside(ref_pos, ref_clip, panel, "copy-ref button");
                assert_compact_button_inside(copy_pos, copy_clip, panel, "duplicate button");
                let cluster_w = (trash_pos.x + half) - (copy_pos.x - half);
                assert!(
                    cluster_w <= crate::variables::COURSE_ACTIONS_FULL_WIDTH + 0.5,
                    "action cluster width {cluster_w:.1} exceeds allocated {} at {size:?}",
                    crate::variables::COURSE_ACTIONS_FULL_WIDTH
                );
                if (row_pos.y - long_pos.y).abs() < 12.0 {
                    assert!(
                        copy_pos.x - half > uses_pos.x,
                        "duplicate button left edge {:.1} spills into Uses at {:.1} at {size:?}",
                        copy_pos.x - half,
                        uses_pos.x
                    );
                }
            }
        }
    }
}

#[test]
fn m91_t5_full_actions_cluster_fits_right_above_threshold() {
    // Window width tuned so Panel::Variables is right above FULL_ACTIONS_MIN_AVAIL (472px),
    // where an un-tightened 94px 3-button cluster would overflow the 86px Actions cell and clip.
    let mut h = TestHarness::new_with_size(course_with_long_name(), (1314.0, 768.0));
    h.editor.ui.dock.enabled = true;
    h.editor.ui.ribbon.visible = true;
    h.widen_right_column();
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
    let half = coursecraft_render::CONTROL_COMPACT * 0.5;
    let score_pos = h.find_text("score_total").expect("score_total row");
    let uses_pos = h
        .find_texts_clipped("2")
        .into_iter()
        .find(|(pos, clip)| panel.contains(clip.center()) && (pos.y - score_pos.y).abs() < 12.0)
        .map(|(pos, _)| pos)
        .expect("Uses count '2' on score_total row");
    let find_row_icon = |h: &mut TestHarness, icon: coursecraft_render::Icon| {
        let cp = icon.codepoint().to_string();
        h.find_texts_clipped(&cp)
            .into_iter()
            .find(|(pos, clip)| panel.contains(clip.center()) && (pos.y - score_pos.y).abs() < 12.0)
    };
    let (trash_pos, trash_clip) =
        find_row_icon(&mut h, coursecraft_render::Icon::Trash).expect("full-actions trash icon");
    let (ref_pos, ref_clip) = find_row_icon(&mut h, coursecraft_render::Icon::BracketsCurly)
        .expect("full-actions copy-ref icon");
    let (copy_pos, copy_clip) =
        find_row_icon(&mut h, coursecraft_render::Icon::Copy).expect("full-actions duplicate icon");

    assert_compact_button_inside(trash_pos, trash_clip, panel, "trash button near threshold");
    assert_compact_button_inside(ref_pos, ref_clip, panel, "copy-ref button near threshold");
    assert_compact_button_inside(
        copy_pos,
        copy_clip,
        panel,
        "duplicate button near threshold",
    );
    let cluster_w = (trash_pos.x + half) - (copy_pos.x - half);
    assert!(
        cluster_w <= crate::variables::COURSE_ACTIONS_FULL_WIDTH + 0.5,
        "action cluster width {cluster_w:.1} exceeds allocated {}",
        crate::variables::COURSE_ACTIONS_FULL_WIDTH
    );
    assert!(
        copy_pos.x - half > uses_pos.x,
        "duplicate button left edge {:.1} spills into Uses at {:.1}",
        copy_pos.x - half,
        uses_pos.x
    );
}

#[test]
fn m91_t5_narrow_variables_panel_uses_overflow_menu_with_all_actions() {
    // Below the full-actions threshold (< 472px), the table collapses row actions into
    // a single "⋯" overflow menu at the right edge of each row without horizontal overflow.
    let mut h = TestHarness::new_with_size(course_with_long_name(), (1260.0, 720.0));
    h.editor.ui.dock.enabled = true;
    h.editor.ui.ribbon.visible = true;
    h.widen_right_column();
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
        .filter(|(pos, clip)| panel.contains(clip.center()) && (pos.y - score_pos.y).abs() < 20.0)
        .collect();
    assert!(
        !dots.is_empty(),
        "expected overflow button on score_total row (y={}, panel={panel:?})",
        score_pos.y
    );
    assert!(
        h.find_texts_clipped(&trash_cp)
            .into_iter()
            .all(|(_, clip)| !panel.contains(clip.center())),
        "narrow panel should collapse row actions into overflow menu"
    );
    for &(pos, clip) in &dots {
        assert_compact_button_inside(pos, clip, panel, "overflow button");
    }

    // First row is `score_total` (in use by a trigger): Delete variable must be disabled.
    h.click_at(dots[0].0);
    h.idle_frame();
    assert!(h.find_text("Duplicate variable").is_some());
    assert!(h.find_text("Copy reference").is_some());
    let (del_pos, del_clip) = h
        .find_text_clipped("Delete variable")
        .expect("Delete variable in overflow menu");
    assert!(
        h.screen_rect.contains(del_pos) && del_clip.contains(del_pos),
        "Delete variable at {del_pos:?} outside screen {:?} / clip {del_clip:?}",
        h.screen_rect
    );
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
    h2.widen_right_column();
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
        .filter(|(pos, clip)| panel2.contains(clip.center()) && (pos.y - spare_pos.y).abs() < 20.0)
        .collect();
    assert_eq!(dots2.len(), 1);
    assert_compact_button_inside(dots2[0].0, dots2[0].1, panel2, "unused row overflow button");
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
        h.widen_right_column();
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
        let hits: Vec<_> = h
            .find_texts_clipped(&copy_cp)
            .into_iter()
            // A row scrolled half out of the shorter right-column panel is cut by its clip.
            .filter(|(pos, clip)| panel.contains(clip.center()) && panel.contains(*pos))
            .collect();
        assert!(
            !hits.is_empty(),
            "expected built-in copy-reference buttons at {size:?}"
        );
        for (pos, clip) in hits {
            assert_compact_button_inside(pos, clip, panel, "built-in copy button");
        }
    }
}
