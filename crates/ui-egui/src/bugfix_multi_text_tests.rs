//! Text formatting on a multiple selection, and typing a font size on the ribbon.

use crate::test_harness::TestHarness;
use coursecraft_course::{Course, ObjectKind};
use egui::{Rect, pos2};

fn harness() -> (TestHarness, Vec<String>) {
    let course: Course = coursecraft_engine::Session::new_course("Multi text").course;
    let mut h = TestHarness::new_with_size(course, (1600.0, 1400.0));
    let slide = h.editor.selection.slide.clone();
    let mut ids = Vec::new();
    for (text, size, y) in [("Small", 16.0, 100.0), ("Large", 32.0, 300.0)] {
        let res = h
            .editor
            .run(
                "object.add",
                serde_json::json!({
                    "slide": slide,
                    "kind": { "type": "text", "text": text,
                              "style": { "font": "Inter", "size": size, "color": "#111111" } },
                    "frame": { "x": 100.0, "y": y, "w": 300.0, "h": 120.0 }
                }),
            )
            .expect("add text");
        ids.push(res["id"].as_str().expect("id").to_owned());
    }
    h.editor.selection.object = Some(ids[0].clone());
    h.editor.selection.also = vec![ids[1].clone()];
    h.editor.ui.ribbon.visible = true;
    h.editor.set_text_unit(crate::text_units::TextUnit::Points);
    h.idle_frame();
    h.idle_frame();
    (h, ids)
}

fn sizes(h: &TestHarness, ids: &[String]) -> Vec<f32> {
    let slide = h
        .editor
        .session
        .course
        .slide(&h.editor.selection.slide)
        .expect("slide");
    ids.iter()
        .map(|id| match &slide.object(id).expect("object").0.kind {
            ObjectKind::Text { style, runs, .. } => {
                runs.first().and_then(|r| r.size).unwrap_or(style.size)
            }
            _ => panic!("text"),
        })
        .collect()
}

fn inspector_size_field(h: &mut TestHarness) -> egui::Pos2 {
    let panel = h.right_panel_rect();
    let style = h.find_text_in("Style", panel).expect("Style row");
    let below = Rect::from_min_max(pos2(panel.min.x, style.y + 8.0), panel.max);
    let size = h.find_text_in("Size", below).expect("Size row");
    pos2(panel.min.x + 150.0, size.y)
}

#[test]
fn dragging_the_size_of_a_mixed_selection_keeps_the_new_size() {
    let (mut h, ids) = harness();
    let field = inspector_size_field(&mut h);
    h.drag_value_by(field, 24.0, 6);
    h.idle_frame();
    h.idle_frame();
    let now = sizes(&h, &ids);
    assert_ne!(now, vec![16.0, 32.0], "the drag changes the sizes");
    assert_eq!(now[0], now[1], "both boxes take the same size");
}

#[test]
fn typing_the_size_of_a_mixed_selection_keeps_the_new_size() {
    let (mut h, ids) = harness();
    let field = inspector_size_field(&mut h);
    h.type_field_then_enter(field, "30");
    h.idle_frame();
    h.idle_frame();
    assert_eq!(sizes(&h, &ids), vec![40.0, 40.0], "30 pt is 40 px");
}

#[test]
fn typing_the_size_a_mixed_field_starts_from_still_applies() {
    let (mut h, ids) = harness();
    let field = inspector_size_field(&mut h);
    h.type_field_then_enter(field, "12");
    h.idle_frame();
    h.idle_frame();
    assert_eq!(sizes(&h, &ids), vec![16.0, 16.0], "12 pt is 16 px");
}

#[test]
fn the_ribbon_size_list_sets_every_selected_text() {
    let (mut h, ids) = harness();
    let changed = crate::text_format::apply(&mut h.editor, &crate::text_format::Change::Size(40.0));
    assert!(changed);
    for _ in 0..4 {
        h.idle_frame();
    }
    assert_eq!(sizes(&h, &ids), vec![40.0, 40.0]);
}

#[test]
fn typing_a_size_then_clicking_the_slide_keeps_it() {
    let (mut h, ids) = harness();
    let field = inspector_size_field(&mut h);
    h.click_at(field);
    h.idle_frame();
    h.press(egui::Key::A, egui::Modifiers::COMMAND);
    h.type_text("30");
    h.idle_frame();
    h.idle_frame();
    let away = h.central_panel_rect().center();
    h.click_at(away);
    h.idle_frame();
    h.idle_frame();
    assert_eq!(sizes(&h, &ids), vec![40.0, 40.0]);
}

fn ribbon_size_field(h: &mut TestHarness) -> egui::Pos2 {
    h.idle_frame();
    let ribbon = h.editor.ui.ribbon.rect;
    h.last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some("Font size") && ribbon.contains(w.bounds.center()))
        .map(|w| w.bounds.center())
        .expect("Font size on the ribbon")
}

#[test]
fn picking_a_size_from_the_ribbon_list_sets_every_selected_text() {
    let (mut h, ids) = harness();
    let field = ribbon_size_field(&mut h);
    h.click_at(field);
    h.idle_frame();
    let pick = h.find_text_last("24").expect("24 in the list");
    h.click_at(pick);
    h.idle_frame();
    h.idle_frame();
    assert_eq!(sizes(&h, &ids), vec![32.0, 32.0]);
}

#[test]
fn a_size_typed_on_the_ribbon_sets_every_selected_text_in_one_step() {
    let (mut h, ids) = harness();
    let field = ribbon_size_field(&mut h);
    let steps = h.editor.session.undo_len();
    h.click_at(field);
    h.idle_frame();
    h.type_text("37.5");
    h.idle_frame();
    h.press(egui::Key::Enter, egui::Modifiers::NONE);
    h.idle_frame();
    assert_eq!(sizes(&h, &ids), vec![50.0, 50.0], "37.5 pt is 50 px");
    assert_eq!(h.editor.session.undo_len(), steps + 1);
    assert!(!egui::Popup::is_any_open(&h.ctx), "the list closes");
}

#[test]
fn a_size_typed_on_the_ribbon_applies_on_a_click_away_and_not_on_escape() {
    let (mut h, ids) = harness();
    let field = ribbon_size_field(&mut h);
    h.click_at(field);
    h.idle_frame();
    h.type_text("30");
    h.idle_frame();
    h.press(egui::Key::Escape, egui::Modifiers::NONE);
    h.idle_frame();
    h.idle_frame();
    assert_eq!(sizes(&h, &ids), vec![16.0, 32.0], "Escape leaves the sizes");
    h.click_at(field);
    h.idle_frame();
    h.type_text("30");
    h.idle_frame();
    let away = h.central_panel_rect().center();
    h.click_at(away);
    h.idle_frame();
    h.idle_frame();
    assert_eq!(sizes(&h, &ids), vec![40.0, 40.0]);
}

#[test]
fn the_rows_of_a_multiple_selection_show_what_was_applied() {
    let (mut h, ids) = harness();
    let field = inspector_size_field(&mut h);
    h.type_field_then_enter(field, "30");
    h.idle_frame();
    h.idle_frame();
    assert_eq!(h.editor.selection.also.len(), 1, "both boxes stay selected");
    assert!(
        h.editor.ui.inline_edit.is_none(),
        "Enter ends the field only"
    );
    let props = &h.editor.ui.properties;
    assert_eq!(props.multi_text_size, "40");
    assert!(!props.multi_text_size_mixed);
    // Every other character change reads back too, and toggles off again.
    for bold in [true, false] {
        assert!(crate::text_format::apply(
            &mut h.editor,
            &crate::text_format::Change::Bold
        ));
        h.idle_frame();
        assert_eq!(h.editor.ui.properties.multi_bold, Some(bold));
    }
    crate::text_format::apply(
        &mut h.editor,
        &crate::text_format::Change::Color("#FF0000".into()),
    );
    h.idle_frame();
    assert_eq!(h.editor.ui.properties.multi_text_color, "#FF0000");
    assert_eq!(sizes(&h, &ids), vec![40.0, 40.0]);
}
