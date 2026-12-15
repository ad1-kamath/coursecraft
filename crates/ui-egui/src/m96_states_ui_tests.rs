//! M96 T4 UI tests: hovering a state card in the States panel previews it on the canvas.

use crate::test_harness::TestHarness;
use coursecraft_course::{Color, Course};
use coursecraft_render::{Hit, Visual, parse_color};
use egui::{Color32, Pos2};

fn course_with_button_states() -> Course {
    Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "c-m96-t4",
            "title": "M96 T4",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "objects": [{
                        "id": "btn1",
                        "name": "Action Button",
                        "frame": { "x": 120.0, "y": 120.0, "w": 220.0, "h": 60.0 },
                        "kind": {
                            "type": "button",
                            "label": "Go",
                            "fill": "#112233",
                            "style": { "font": "Inter", "size": 18.0, "color": "#FFFFFF" }
                        },
                        "states": [
                            { "name": "hover", "fill": "#445566" },
                            { "name": "selected", "fill": "#778899" }
                        ]
                    }]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course")
}

fn setup_states_panel() -> TestHarness {
    let mut h = TestHarness::new(course_with_button_states());
    h.editor.selection.slide = "s1".to_owned();
    h.editor.selection.set_many(["btn1".to_owned()]);
    crate::dock::reveal(&mut h.editor, crate::dock::Panel::States);
    h.editor.ui.bottom_tab = crate::BottomTab::States;
    h.idle_frame();
    h.idle_frame();
    h
}

fn composed_button_fill(h: &TestHarness, obj_id: &str) -> Color32 {
    h.editor
        .ui
        .canvas_compose_cache
        .items()
        .iter()
        .find_map(|item| match (&item.hit, &item.visual) {
            (Hit::Object(id), Visual::Button { fill, .. }) if id == obj_id => Some(*fill),
            _ => None,
        })
        .expect("button in canvas_compose_cache")
}

fn color_hex(hex: &str) -> Color32 {
    parse_color(&Color(hex.to_owned())).expect("valid hex color")
}

#[test]
fn m96_t4_hover_state_card_previews_and_leaving_restores() {
    let mut h = setup_states_panel();
    let rev_before = h.editor.session.revision;
    assert!(!h.editor.session.can_undo());
    assert_eq!(composed_button_fill(&h, "btn1"), color_hex("#112233"));

    let hover_rect = *h
        .editor
        .ui
        .states
        .state_row_rects
        .get("hover")
        .expect("hover state card rect");
    h.hover_at(hover_rect.center());
    h.idle_frame();

    assert_eq!(
        h.editor.ui.states.hovered_state_preview.as_deref(),
        Some("hover")
    );
    assert_eq!(composed_button_fill(&h, "btn1"), color_hex("#445566"));
    assert_eq!(h.editor.session.revision, rev_before);
    assert!(!h.editor.session.can_undo());

    // Move pointer off the card strip back to the canvas; preview returns to Normal.
    let away = Pos2::new(
        h.central_panel_rect().min.x + 20.0,
        h.central_panel_rect().min.y + 20.0,
    );
    h.hover_at(away);
    h.idle_frame();

    assert_eq!(h.editor.ui.states.hovered_state_preview, None);
    assert_eq!(composed_button_fill(&h, "btn1"), color_hex("#112233"));
    assert_eq!(h.editor.session.revision, rev_before);
    assert!(!h.editor.session.can_undo());
}

#[test]
fn m96_t4_hover_normal_card_while_custom_preview_clicked() {
    let mut h = setup_states_panel();

    let selected_rect = *h
        .editor
        .ui
        .states
        .state_row_rects
        .get("selected")
        .expect("selected state card rect");
    h.click_at(selected_rect.center());
    h.idle_frame();
    assert_eq!(h.editor.ui.preview_state.as_deref(), Some("selected"));
    assert_eq!(composed_button_fill(&h, "btn1"), color_hex("#778899"));

    let normal_rect = *h
        .editor
        .ui
        .states
        .state_row_rects
        .get("normal")
        .expect("normal state card rect");
    h.hover_at(normal_rect.center());
    h.idle_frame();

    assert_eq!(
        h.editor.ui.states.hovered_state_preview.as_deref(),
        Some("normal")
    );
    assert_eq!(composed_button_fill(&h, "btn1"), color_hex("#112233"));

    // Move pointer away; canvas returns to the clicked "selected" preview.
    let away = Pos2::new(
        h.central_panel_rect().min.x + 20.0,
        h.central_panel_rect().min.y + 20.0,
    );
    h.hover_at(away);
    h.idle_frame();

    assert_eq!(h.editor.ui.states.hovered_state_preview, None);
    assert_eq!(h.editor.ui.preview_state.as_deref(), Some("selected"));
    assert_eq!(composed_button_fill(&h, "btn1"), color_hex("#778899"));
}

#[test]
fn m96_t4_hover_card_in_edit_state_mode_does_not_override_canvas() {
    let mut h = setup_states_panel();

    h.editor.enter_edit_state("s1", "btn1", "hover");
    h.idle_frame();
    assert!(h.editor.ui.editing_state.is_some());
    assert_eq!(composed_button_fill(&h, "btn1"), color_hex("#445566"));

    let selected_rect = *h
        .editor
        .ui
        .states
        .state_row_rects
        .get("selected")
        .expect("selected state card rect");
    h.hover_at(selected_rect.center());
    h.idle_frame();

    assert_eq!(h.editor.ui.states.hovered_state_preview, None);
    assert_eq!(composed_button_fill(&h, "btn1"), color_hex("#445566"));
}

#[test]
fn m96_t4_switching_away_from_states_panel_clears_hover_preview() {
    let mut h = setup_states_panel();
    let hover_rect = *h
        .editor
        .ui
        .states
        .state_row_rects
        .get("hover")
        .expect("hover state card rect");
    h.hover_at(hover_rect.center());
    h.idle_frame();

    assert_eq!(
        h.editor.ui.states.hovered_state_preview.as_deref(),
        Some("hover")
    );
    assert_eq!(composed_button_fill(&h, "btn1"), color_hex("#445566"));

    // Switch away from the States panel so show_states_tab stops running.
    crate::dock::reveal(&mut h.editor, crate::dock::Panel::Timeline);
    h.editor.ui.bottom_tab = crate::BottomTab::Timeline;
    h.idle_frame();
    h.idle_frame();

    assert_eq!(h.editor.ui.states.hovered_state_preview, None);
    assert_eq!(h.editor.ui.states.hovered_state_pass, None);
    assert_eq!(composed_button_fill(&h, "btn1"), color_hex("#112233"));
}

fn course_with_two_buttons() -> Course {
    Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "c-m96-t4-two",
            "title": "M96 T4 Two Buttons",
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
                            "name": "Button One",
                            "frame": { "x": 120.0, "y": 120.0, "w": 220.0, "h": 60.0 },
                            "kind": {
                                "type": "button",
                                "label": "One",
                                "fill": "#112233",
                                "style": { "font": "Inter", "size": 18.0, "color": "#FFFFFF" }
                            },
                            "states": [
                                { "name": "hover", "fill": "#445566" }
                            ]
                        },
                        {
                            "id": "btn2",
                            "name": "Button Two",
                            "frame": { "x": 420.0, "y": 120.0, "w": 220.0, "h": 60.0 },
                            "kind": {
                                "type": "button",
                                "label": "Two",
                                "fill": "#224466",
                                "style": { "font": "Inter", "size": 18.0, "color": "#FFFFFF" }
                            },
                            "states": [
                                { "name": "hover", "fill": "#88AA22" }
                            ]
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course")
}

#[test]
fn m96_t4_multi_selection_and_selection_change_clear_hover_preview() {
    let mut h = TestHarness::new(course_with_two_buttons());
    h.editor.selection.slide = "s1".to_owned();
    h.editor.selection.set_many(["btn1".to_owned()]);
    crate::dock::reveal(&mut h.editor, crate::dock::Panel::States);
    h.editor.ui.bottom_tab = crate::BottomTab::States;
    h.idle_frame();
    h.idle_frame();

    let hover_rect = *h
        .editor
        .ui
        .states
        .state_row_rects
        .get("hover")
        .expect("hover state card rect");
    h.hover_at(hover_rect.center());
    h.idle_frame();
    assert_eq!(composed_button_fill(&h, "btn1"), color_hex("#445566"));

    // Multi-selection keeps `btn1` as primary object, so hover preview must clear and not render.
    h.editor
        .selection
        .set_many(["btn1".to_owned(), "btn2".to_owned()]);
    h.idle_frame();
    assert_eq!(h.editor.ui.states.hovered_state_preview, None);
    assert_eq!(h.editor.ui.states.hovered_state_pass, None);
    assert_eq!(composed_button_fill(&h, "btn1"), color_hex("#112233"));

    // Re-select btn1 and hover its "hover" card again.
    h.editor.selection.set_many(["btn1".to_owned()]);
    h.idle_frame();
    let hover_rect = *h
        .editor
        .ui
        .states
        .state_row_rects
        .get("hover")
        .expect("hover state card rect");
    h.hover_at(hover_rect.center());
    h.idle_frame();
    assert_eq!(composed_button_fill(&h, "btn1"), color_hex("#445566"));

    // Switch selection to btn2 while switching away from States panel: btn2 must never show its hover fill.
    crate::dock::reveal(&mut h.editor, crate::dock::Panel::Timeline);
    h.editor.ui.bottom_tab = crate::BottomTab::Timeline;
    h.editor.selection.set_many(["btn2".to_owned()]);
    h.idle_frame();
    assert_eq!(h.editor.ui.states.hovered_state_preview, None);
    assert_eq!(h.editor.ui.states.hovered_state_pass, None);
    assert_eq!(composed_button_fill(&h, "btn2"), color_hex("#224466"));
    h.idle_frame();
    assert_eq!(composed_button_fill(&h, "btn2"), color_hex("#224466"));
}

#[test]
fn m96_t4_course_reload_clears_hover_preview() {
    let mut h = setup_states_panel();
    let hover_rect = *h
        .editor
        .ui
        .states
        .state_row_rects
        .get("hover")
        .expect("hover state card rect");
    h.hover_at(hover_rect.center());
    h.idle_frame();
    assert_eq!(
        h.editor.ui.states.hovered_state_preview.as_deref(),
        Some("hover")
    );

    h.editor.replace_course(course_with_button_states());
    assert_eq!(h.editor.ui.states.hovered_state_preview, None);
    assert_eq!(h.editor.ui.states.hovered_state_pass, None);
}
