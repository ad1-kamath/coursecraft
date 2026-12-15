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

fn composed_item_dimmed(h: &TestHarness, obj_id: &str) -> bool {
    h.editor
        .ui
        .canvas_compose_cache
        .items()
        .iter()
        .find_map(|item| match &item.hit {
            Hit::Object(id) if id == obj_id => Some(item.dimmed),
            _ => None,
        })
        .expect("object in canvas_compose_cache")
}

fn slide_to_screen(h: &mut TestHarness, x: f32, y: f32) -> Pos2 {
    if h.editor.ui.last_slide_rect.is_none() {
        h.idle_frame();
    }
    let slide_rect = h.editor.ui.last_slide_rect.expect("slide_rect");
    let scale = slide_rect.width() / h.editor.session.course.slide_size.w as f32;
    egui::pos2(slide_rect.min.x + x * scale, slide_rect.min.y + y * scale)
}

#[test]
fn m96_t5_dim_toggle_defaults_on_toggles_off_and_remembers_for_session() {
    let mut h = TestHarness::new(course_with_two_buttons());
    h.editor.selection.slide = "s1".to_owned();
    h.editor.selection.set_many(["btn1".to_owned()]);
    h.editor.enter_edit_state("s1", "btn1", "hover");
    h.idle_frame();
    h.idle_frame();

    assert!(h.editor.ui.dim_other_objects_in_edit_state);
    assert!(!composed_item_dimmed(&h, "btn1"));
    assert!(composed_item_dimmed(&h, "btn2"));

    let rev_before = h.editor.session.revision;
    let toggle_rect = h
        .editor
        .ui
        .edit_state_dim_toggle_rect
        .expect("dim toggle rect");
    h.click_at(toggle_rect.center());
    h.idle_frame();

    assert!(!h.editor.ui.dim_other_objects_in_edit_state);
    assert!(!composed_item_dimmed(&h, "btn1"));
    assert!(!composed_item_dimmed(&h, "btn2"));
    assert_eq!(h.editor.session.revision, rev_before);
    assert!(!h.editor.session.can_undo());

    // Clicking btn2 while dimming is OFF must not select or move btn2.
    let btn2_center = slide_to_screen(&mut h, 530.0, 150.0);
    h.click_at(btn2_center);
    h.idle_frame();
    assert_eq!(
        h.editor
            .ui
            .editing_state
            .as_ref()
            .map(|s| s.object_id.as_str()),
        Some("btn1")
    );
    assert_eq!(h.editor.selection.object.as_deref(), Some("btn1"));

    // Exit and re-enter Edit-State Mode: toggle stays OFF for the session.
    h.editor.exit_edit_state();
    h.idle_frame();
    h.editor.enter_edit_state("s1", "btn1", "hover");
    h.idle_frame();
    assert!(!h.editor.ui.dim_other_objects_in_edit_state);
    assert!(!composed_item_dimmed(&h, "btn2"));
}

#[test]
fn m96_t5_eyedropper_samples_undimmed_while_dim_toggle_is_on() {
    let mut h = TestHarness::new(course_with_two_buttons());
    h.editor.selection.slide = "s1".to_owned();
    h.editor.selection.set_many(["btn1".to_owned()]);
    h.editor.enter_edit_state("s1", "btn1", "hover");
    h.idle_frame();
    h.idle_frame();

    assert!(h.editor.ui.dim_other_objects_in_edit_state);
    assert!(composed_item_dimmed(&h, "btn2"));

    crate::eyedropper::start_pick(&h.ctx, "test_fill".to_owned());
    h.idle_frame();
    assert!(crate::eyedropper::is_active(&h.ctx));
    assert!(!composed_item_dimmed(&h, "btn2"));

    crate::eyedropper::cancel_pick(&h.ctx);
    h.idle_frame();
    assert!(!crate::eyedropper::is_active(&h.ctx));
    assert!(composed_item_dimmed(&h, "btn2"));
}

#[test]
fn m96_t5_edit_state_banner_fits_1280x720() {
    let mut h = TestHarness::new_with_size(course_with_two_buttons(), (1280.0, 720.0));
    h.editor.selection.slide = "s1".to_owned();
    h.editor.selection.set_many(["btn1".to_owned()]);
    h.editor.enter_edit_state("s1", "btn1", "hover");
    h.idle_frame();
    h.idle_frame();

    let toggle_rect = h
        .editor
        .ui
        .edit_state_dim_toggle_rect
        .expect("dim toggle rect");
    let (done_pos, _done_clip) = h
        .find_text_clipped("Done editing")
        .expect("Done editing button");
    let viewport = h.ctx.content_rect();

    assert!(
        viewport.contains_rect(toggle_rect),
        "toggle_rect {toggle_rect:?} outside viewport {viewport:?}"
    );
    assert!(
        !toggle_rect.contains(done_pos) && toggle_rect.max.x < done_pos.x,
        "toggle_rect {toggle_rect:?} overlaps or crosses done_pos {done_pos:?}"
    );
}

const TINY_PNG_T6: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00,
    0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE,
    0x42, 0x60, 0x82,
];

fn course_with_picture_button_and_shape() -> Course {
    Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "c-m96-t6",
            "title": "M96 T6",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "objects": [
                        {
                            "id": "img1",
                            "name": "Hero Photo",
                            "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 150.0 },
                            "kind": {
                                "type": "image",
                                "src": "media/base.png",
                                "alt": "Base"
                            }
                        },
                        {
                            "id": "btn1",
                            "name": "Action Button",
                            "frame": { "x": 360.0, "y": 100.0, "w": 180.0, "h": 60.0 },
                            "kind": {
                                "type": "button",
                                "label": "Go",
                                "fill": "#112233",
                                "style": { "font": "Inter", "size": 18.0, "color": "#FFFFFF" }
                            }
                        },
                        {
                            "id": "shp1",
                            "name": "Box",
                            "frame": { "x": 600.0, "y": 100.0, "w": 140.0, "h": 140.0 },
                            "kind": {
                                "type": "shape",
                                "shape": "rectangle",
                                "fill": "#334455"
                            }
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
fn m96_t6_state_name_from_file_name_cleans_matches_builtins_and_deduplicates() {
    let mut taken = std::collections::BTreeSet::new();
    assert_eq!(
        crate::states::state_name_from_file_name("Hover.PNG", &mut taken),
        "hover"
    );
    assert_eq!(
        crate::states::state_name_from_file_name("C:\\pics\\Disabled.jpg", &mut taken),
        "disabled"
    );
    assert_eq!(
        crate::states::state_name_from_file_name("/tmp/Drop Correct.png", &mut taken),
        "drop_correct"
    );
    assert_eq!(
        crate::states::state_name_from_file_name("happy_cat.png", &mut taken),
        "happy_cat"
    );
    assert_eq!(
        crate::states::state_name_from_file_name("happy_cat.png", &mut taken),
        "happy_cat 2"
    );
    assert_eq!(
        crate::states::state_name_from_file_name("normal.png", &mut taken),
        "normal 2"
    );
    assert_eq!(
        crate::states::state_name_from_file_name(".png", &mut taken),
        "state"
    );
    let long = format!("{}.png", "a".repeat(80));
    let long_name = crate::states::state_name_from_file_name(&long, &mut taken);
    assert!(long_name.chars().count() <= coursecraft_course::MAX_STATE_NAME_CHARS);
    assert_eq!(
        long_name.chars().count(),
        coursecraft_course::MAX_STATE_NAME_CHARS
    );
}

#[test]
fn m96_t6_add_states_from_pictures_adds_media_and_undoes_in_one_step() {
    let mut h = TestHarness::new(course_with_picture_button_and_shape());
    h.editor.media.push(
        "media/base.png".to_owned(),
        std::sync::Arc::from(TINY_PNG_T6),
    );

    let files = vec![
        ("Hover.png".to_owned(), TINY_PNG_T6.to_vec()),
        ("Selected.png".to_owned(), TINY_PNG_T6.to_vec()),
        ("happy.png".to_owned(), TINY_PNG_T6.to_vec()),
    ];
    let added = h.editor.add_states_from_pictures("s1", "img1", &files);
    assert_eq!(added, 3);

    let (obj, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.object("img1"))
        .expect("img1");
    let names: Vec<&str> = obj.states.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, vec!["hover", "selected", "happy"]);
    for st in &obj.states {
        let src = st.src.as_deref().expect("state src");
        assert!(h.editor.media.contains(src), "missing media {src}");
    }

    h.editor
        .run("edit.undo", serde_json::json!({}))
        .expect("undo");
    let (obj_after_undo, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.object("img1"))
        .expect("img1");
    assert!(obj_after_undo.states.is_empty());

    h.editor
        .run("edit.redo", serde_json::json!({}))
        .expect("redo");
    let (obj_after_redo, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.object("img1"))
        .expect("img1");
    assert_eq!(obj_after_redo.states.len(), 3);
}

#[test]
fn m96_t6_button_shown_only_for_pictures_and_emits_request() {
    let mut h = TestHarness::new(course_with_picture_button_and_shape());
    h.editor.media.push(
        "media/base.png".to_owned(),
        std::sync::Arc::from(TINY_PNG_T6),
    );
    h.editor.selection.slide = "s1".to_owned();
    h.editor.selection.set_many(["img1".to_owned()]);
    crate::dock::reveal(&mut h.editor, crate::dock::Panel::States);
    h.editor.ui.bottom_tab = crate::BottomTab::States;
    h.idle_frame();
    h.idle_frame();

    let btn_rect = h
        .editor
        .ui
        .states
        .add_from_pictures_rect
        .expect("Add states from pictures button shown for Image");
    let requests = h.click_at_requests(btn_rect.center());
    assert!(
        requests.contains(&crate::EditorRequest::PickStatePictures {
            slide: "s1".to_owned(),
            object: "img1".to_owned(),
        }),
        "expected PickStatePictures request, got {requests:?}"
    );

    h.editor.selection.set_many(["btn1".to_owned()]);
    h.idle_frame();
    h.idle_frame();
    assert!(
        h.editor.ui.states.add_from_pictures_rect.is_none(),
        "Add states from pictures button must not appear on a Button"
    );

    h.editor.selection.set_many(["shp1".to_owned()]);
    h.idle_frame();
    h.idle_frame();
    assert!(
        h.editor.ui.states.add_from_pictures_rect.is_none(),
        "Add states from pictures button must not appear on a Shape"
    );
}
