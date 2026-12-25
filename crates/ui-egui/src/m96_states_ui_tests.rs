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

    h.open_add_state_menu();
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
    h.open_add_state_menu();
    assert!(
        h.editor.ui.states.add_from_pictures_rect.is_none(),
        "Add states from pictures button must not appear on a Button"
    );

    h.editor.selection.set_many(["shp1".to_owned()]);
    h.idle_frame();
    h.open_add_state_menu();
    assert!(
        h.editor.ui.states.add_from_pictures_rect.is_none(),
        "Add states from pictures button must not appear on a Shape"
    );
}

#[test]
fn m96_t6_truncated_name_trims_trailing_space_and_avoids_batch_collision() {
    let prefix63 = "a".repeat(63);
    let spaced_file = format!("{prefix63} extra.png");
    let exact_file = format!("{prefix63}.png");

    let mut taken = std::collections::BTreeSet::new();
    let first = crate::states::state_name_from_file_name(&spaced_file, &mut taken);
    assert_eq!(first, prefix63);
    assert_eq!(first, first.trim_end());
    let second = crate::states::state_name_from_file_name(&exact_file, &mut taken);
    assert_ne!(second, first);
    assert_eq!(second, second.trim_end());
    assert!(second.chars().count() <= coursecraft_course::MAX_STATE_NAME_CHARS);

    // Importing both in a single batch must succeed without rolling back.
    let mut h = TestHarness::new(course_with_picture_button_and_shape());
    h.editor.media.push(
        "media/base.png".to_owned(),
        std::sync::Arc::from(TINY_PNG_T6),
    );
    h.editor.selection.slide = "s1".to_owned();
    h.editor.selection.set_many(["img1".to_owned()]);

    let added = h.editor.add_states_from_pictures(
        "s1",
        "img1",
        &[
            (spaced_file.clone(), TINY_PNG_T6.to_vec()),
            (exact_file, TINY_PNG_T6.to_vec()),
        ],
    );
    assert_eq!(added, 2);
    assert_eq!(
        h.editor.ui.preview_state.as_deref(),
        Some(prefix63.as_str())
    );

    // Importing the spaced file again when the 63-char state already exists must deduplicate cleanly.
    let added_again =
        h.editor
            .add_states_from_pictures("s1", "img1", &[(spaced_file, TINY_PNG_T6.to_vec())]);
    assert_eq!(added_again, 1);
    let (obj, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.object("img1"))
        .expect("img1");
    assert_eq!(obj.states.len(), 3);
    assert!(obj.states.iter().all(|s| s.name == s.name.trim()));
}

#[test]
fn m96_t6_states_header_picture_button_reachable_at_three_window_sizes() {
    for docked in [true, false] {
        let layout_label = if docked { "docked+ribbon" } else { "fixed" };
        for initial_hidden in [false, true] {
            let init_label = if initial_hidden { "hidden" } else { "normal" };
            for (w, h_px) in [(1280.0, 720.0), (1366.0, 768.0), (1536.0, 864.0)] {
                let ctx_desc = format!("{w}x{h_px} {layout_label} initial={init_label}");
                let mut course = course_with_picture_button_and_shape();
                if initial_hidden
                    && let Some(slide) = course.slide_mut("s1")
                    && let Some(obj) = slide.objects.iter_mut().find(|o| o.id == "img1")
                {
                    obj.initial_state = "hidden".to_owned();
                }
                let mut h = TestHarness::new_with_size(course, (w, h_px));
                h.editor.media.push(
                    "media/base.png".to_owned(),
                    std::sync::Arc::from(TINY_PNG_T6),
                );
                if docked {
                    h.editor
                        .set_layout_prefs(&crate::dock::LayoutPrefs::default());
                    crate::dock::reveal(&mut h.editor, crate::dock::Panel::States);
                } else {
                    h.editor.ui.bottom_tab = crate::BottomTab::States;
                }
                h.editor.selection.slide = "s1".to_owned();
                h.editor.selection.set_many(["img1".to_owned()]);
                h.idle_frame();
                h.idle_frame();

                h.open_add_state_menu();
                // The menu may open past the panel's edge, never past the window's.
                let win = h.screen_rect;
                let panel = if docked {
                    h.editor
                        .ui
                        .dock
                        .rect(crate::dock::Panel::States)
                        .unwrap_or_else(|| panic!("{ctx_desc}: missing docked States rect"))
                } else {
                    win
                };
                let container = win;

                let btn_rect = h
                    .editor
                    .ui
                    .states
                    .add_from_pictures_rect
                    .unwrap_or_else(|| panic!("{ctx_desc}: missing add_from_pictures_rect"));
                assert!(
                    btn_rect.width() > 40.0 && btn_rect.height() >= 20.0,
                    "{ctx_desc}: invalid add_from_pictures_rect {btn_rect:?}"
                );
                assert!(
                    container.contains_rect(btn_rect) && win.contains_rect(btn_rect),
                    "{ctx_desc}: add_from_pictures_rect {btn_rect:?} must fit inside container {container:?} and window {win:?}"
                );

                let (text_pos, text_clip) = h
                    .find_texts_clipped("Add states from pictures…")
                    .into_iter()
                    .find(|(pos, _)| container.contains(*pos))
                    .unwrap_or_else(|| {
                        panic!("{ctx_desc}: missing 'Add states from pictures…' text inside {container:?}")
                    });
                assert!(
                    win.contains(text_pos)
                        && container.contains(text_pos)
                        && text_clip.contains(text_pos)
                        && text_clip.contains_rect(btn_rect.shrink(1.0)),
                    "{ctx_desc}: button {btn_rect:?} / text {text_pos:?} clipped by {text_clip:?}"
                );

                let toggle_rect = h
                    .editor
                    .ui
                    .states
                    .edit_toggle_rect
                    .unwrap_or_else(|| panic!("{ctx_desc}: missing edit_toggle_rect"));
                assert!(
                    !btn_rect.intersects(toggle_rect),
                    "{ctx_desc}: button {btn_rect:?} must not overlap edit toggle {toggle_rect:?}"
                );

                if docked {
                    // In the tab strip, just above the panel's body.
                    let strip =
                        egui::Rect::from_min_max(panel.min - egui::vec2(0.0, 32.0), panel.max);
                    let collapse_rect = h
                        .last_widgets
                        .iter()
                        .find(|n| {
                            n.role == egui::accesskit::Role::Button
                                && n.label.as_deref() == Some("Collapse bottom panel")
                                && strip.contains_rect(n.bounds)
                        })
                        .map(|n| n.bounds)
                        .unwrap_or_else(|| {
                            panic!("{ctx_desc}: missing 'Collapse bottom panel' button inside {panel:?}")
                        });
                    assert!(
                        !btn_rect.intersects(collapse_rect),
                        "{ctx_desc}: button {btn_rect:?} must not overlap collapse button {collapse_rect:?}"
                    );
                }

                let normal_card = *h
                    .editor
                    .ui
                    .states
                    .state_row_rects
                    .get("normal")
                    .unwrap_or_else(|| panic!("{ctx_desc}: missing normal card rect"));
                assert!(
                    panel.contains_rect(normal_card),
                    "{ctx_desc}: the card {normal_card:?} must be whole inside {panel:?}"
                );
            }
        }
    }
}

#[test]
fn m96_t6_preview_state_only_updates_when_target_object_is_selected() {
    let mut h = TestHarness::new(course_with_picture_button_and_shape());
    h.editor.media.push(
        "media/base.png".to_owned(),
        std::sync::Arc::from(TINY_PNG_T6),
    );
    h.editor.selection.slide = "s1".to_owned();
    h.editor.selection.set_many(["btn1".to_owned()]);
    h.editor.ui.preview_state = None;

    // Selection is on btn1: importing states onto img1 must not touch preview_state.
    let added = h.editor.add_states_from_pictures(
        "s1",
        "img1",
        &[("Hover.png".to_owned(), TINY_PNG_T6.to_vec())],
    );
    assert_eq!(added, 1);
    assert_eq!(h.editor.ui.preview_state, None);

    // Multi-selection including img1 must also not overwrite preview_state.
    h.editor
        .selection
        .set_many(["img1".to_owned(), "btn1".to_owned()]);
    let added_multi = h.editor.add_states_from_pictures(
        "s1",
        "img1",
        &[("Down.png".to_owned(), TINY_PNG_T6.to_vec())],
    );
    assert_eq!(added_multi, 1);
    assert_eq!(h.editor.ui.preview_state, None);

    // Single selection on img1 updates preview_state to the first added state.
    h.editor.selection.set_many(["img1".to_owned()]);
    let added_sel = h.editor.add_states_from_pictures(
        "s1",
        "img1",
        &[("Selected.png".to_owned(), TINY_PNG_T6.to_vec())],
    );
    assert_eq!(added_sel, 1);
    assert_eq!(h.editor.ui.preview_state.as_deref(), Some("selected"));
}

fn course_with_t7_states(states: serde_json::Value) -> Course {
    Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "c-m96-t7",
            "title": "M96 T7",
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
                        "states": states
                    }]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course")
}

fn setup_t7_states_panel(states: serde_json::Value) -> TestHarness {
    let mut h = TestHarness::new(course_with_t7_states(states));
    h.editor.selection.slide = "s1".to_owned();
    h.editor.selection.set_many(["btn1".to_owned()]);
    crate::dock::reveal(&mut h.editor, crate::dock::Panel::States);
    h.editor.ui.bottom_tab = crate::BottomTab::States;
    h.idle_frame();
    h.idle_frame();
    h
}

fn trigger_inline_rename_and_enter(h: &mut TestHarness, from: &str, to: &str) {
    let card_rect = *h
        .editor
        .ui
        .states
        .state_row_rects
        .get(from)
        .expect("state card rect");
    let label_pos = h
        .find_text_in(&crate::states::state_label(from), card_rect)
        .expect("state card label position");
    h.double_click_at(label_pos);
    h.idle_frame();
    assert_eq!(
        h.editor.ui.states.renaming_state.as_deref(),
        Some(from),
        "double-clicking state label should start inline rename"
    );
    h.press(egui::Key::A, egui::Modifiers::COMMAND);
    h.type_text(to);
    h.press(egui::Key::Enter, egui::Modifiers::NONE);
    h.idle_frame();
}

#[test]
fn m96_t7_builtin_cards_show_auto_marker_and_custom_cards_do_not() {
    let h = setup_t7_states_panel(serde_json::json!([
        { "name": "hover", "fill": "#445566" },
        { "name": "disabled", "fill": "#778899" },
        { "name": "drop_correct", "fill": "#22AA44" },
        { "name": "highlight", "fill": "#AA8822" }
    ]));

    let badges = &h.editor.ui.states.builtin_badge_rects;
    assert!(badges.contains_key("hover"));
    assert!(badges.contains_key("disabled"));
    assert!(badges.contains_key("drop_correct"));
    assert!(!badges.contains_key("normal"));
    assert!(!badges.contains_key("highlight"));
}

#[test]
fn m96_t7_rename_builtin_to_custom_prompts_cancel_and_confirm() {
    let mut h = setup_t7_states_panel(serde_json::json!([
        { "name": "hover", "fill": "#445566" }
    ]));

    trigger_inline_rename_and_enter(&mut h, "hover", "glow");

    assert!(h.editor.ui.states.pending_builtin_rename.is_some());
    assert!(h.editor.modal_dialog_open());
    assert!(
        h.find_text("This state will no longer change automatically.")
            .is_some()
    );

    let cancel_pos = h.find_text_last("Cancel").expect("Cancel button");
    h.click_at(cancel_pos);
    h.idle_frame();

    assert!(h.editor.ui.states.pending_builtin_rename.is_none());
    assert!(!h.editor.modal_dialog_open());
    assert!(!h.editor.session.can_undo());
    let obj = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.object("btn1"))
        .map(|(o, _)| o)
        .expect("btn1");
    assert!(obj.has_state("hover"));
    assert!(!obj.has_state("glow"));

    // Rename again and confirm.
    h.advance_time(0.5);
    trigger_inline_rename_and_enter(&mut h, "hover", "glow");
    assert!(h.editor.ui.states.pending_builtin_rename.is_some());

    let rename_pos = h.find_text_last("Rename state").expect("Rename button");
    h.click_at(rename_pos);
    h.idle_frame();

    assert!(h.editor.ui.states.pending_builtin_rename.is_none());
    assert!(!h.editor.modal_dialog_open());
    assert!(h.editor.session.can_undo());
    let obj = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.object("btn1"))
        .map(|(o, _)| o)
        .expect("btn1");
    assert!(!obj.has_state("hover"));
    assert!(obj.has_state("glow"));

    // One undo step restores "hover".
    h.editor.session.undo().expect("undo");
    let obj = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.object("btn1"))
        .map(|(o, _)| o)
        .expect("btn1");
    assert!(obj.has_state("hover"));
    assert!(!obj.has_state("glow"));
}

#[test]
fn m96_t7_rename_custom_to_builtin_succeeds_without_modal_and_sets_notice() {
    let mut h = setup_t7_states_panel(serde_json::json!([
        { "name": "glow", "fill": "#445566" }
    ]));

    trigger_inline_rename_and_enter(&mut h, "glow", "visited");

    assert!(h.editor.ui.states.pending_builtin_rename.is_none());
    assert!(!h.editor.modal_dialog_open());
    let obj = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.object("btn1"))
        .map(|(o, _)| o)
        .expect("btn1");
    assert!(!obj.has_state("glow"));
    assert!(obj.has_state("visited"));

    let status = h
        .editor
        .ui
        .status_message
        .as_ref()
        .map(|(m, _)| m.as_str())
        .unwrap_or("");
    assert!(
        status.contains("Visited") && status.contains("react automatically"),
        "expected automatic-reaction status notice, got {status:?}"
    );
}

#[test]
fn m96_t7_inline_rename_consumes_enter_without_auto_confirming_modal() {
    let mut h = setup_t7_states_panel(serde_json::json!([
        { "name": "hover", "fill": "#445566" }
    ]));

    // Enter Edit-State Mode so `card_strip_focused` is false before renaming.
    h.editor.enter_edit_state("s1", "btn1", "hover");
    h.idle_frame();
    assert!(!h.editor.ui.states.card_strip_focused);

    let card_rect = *h
        .editor
        .ui
        .states
        .state_row_rects
        .get("hover")
        .expect("hover card rect");
    let menu_pos = h
        .find_text_in(
            &coursecraft_render::Icon::DotsThree.codepoint().to_string(),
            card_rect,
        )
        .expect("hover card overflow button");
    h.click_at(menu_pos);
    h.idle_frame();
    let rename_pos = h.find_text_last("Rename…").expect("Rename… menu item");
    h.click_at(rename_pos);
    h.idle_frame();
    assert_eq!(h.editor.ui.states.renaming_state.as_deref(), Some("hover"));
    assert!(!h.editor.ui.states.card_strip_focused);

    h.press(egui::Key::A, egui::Modifiers::COMMAND);
    h.type_text("glow");
    h.press(egui::Key::Enter, egui::Modifiers::NONE);
    h.idle_frame();

    assert!(
        h.editor.ui.states.pending_builtin_rename.is_some(),
        "Enter in inline rename must open the confirmation modal rather than auto-confirming it"
    );
    assert!(h.editor.modal_dialog_open());
    let obj = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.object("btn1"))
        .map(|(o, _)| o)
        .expect("btn1");
    assert!(obj.has_state("hover"));
    assert!(!obj.has_state("glow"));
}

#[test]
fn m96_t7_rename_modal_keyboard_escape_and_enter_not_stolen_by_card_strip() {
    let mut h = setup_t7_states_panel(serde_json::json!([
        { "name": "hover", "fill": "#445566" }
    ]));

    // Double-clicking the card label focuses the card strip.
    trigger_inline_rename_and_enter(&mut h, "hover", "glow");
    assert!(h.editor.ui.states.card_strip_focused);
    assert!(h.editor.ui.states.pending_builtin_rename.is_some());
    assert!(h.editor.modal_dialog_open());

    // Hovering a card behind the open modal must not activate hover preview.
    let hover_rect = *h
        .editor
        .ui
        .states
        .state_row_rects
        .get("hover")
        .expect("hover card rect");
    h.hover_at(hover_rect.center());
    h.idle_frame();
    assert_eq!(h.editor.ui.states.hovered_state_preview, None);

    // Escape cancels the modal instead of being eaten by card-strip shortcuts.
    h.press(egui::Key::Escape, egui::Modifiers::NONE);
    h.idle_frame();
    assert!(h.editor.ui.states.pending_builtin_rename.is_none());
    assert!(!h.editor.modal_dialog_open());
    let obj = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.object("btn1"))
        .map(|(o, _)| o)
        .expect("btn1");
    assert!(obj.has_state("hover"));
    assert!(!obj.has_state("glow"));

    // Rename again and press Enter to confirm via keyboard.
    h.advance_time(0.5);
    trigger_inline_rename_and_enter(&mut h, "hover", "glow");
    assert!(h.editor.ui.states.card_strip_focused);
    assert!(h.editor.ui.states.pending_builtin_rename.is_some());

    h.press(egui::Key::Enter, egui::Modifiers::NONE);
    h.idle_frame();
    assert!(h.editor.ui.states.pending_builtin_rename.is_none());
    assert!(!h.editor.modal_dialog_open());
    let obj = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.object("btn1"))
        .map(|(o, _)| o)
        .expect("btn1");
    assert!(!obj.has_state("hover"));
    assert!(obj.has_state("glow"));

    h.editor.session.undo().expect("undo");
    let obj = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.object("btn1"))
        .map(|(o, _)| o)
        .expect("btn1");
    assert!(obj.has_state("hover"));
    assert!(!obj.has_state("glow"));
}

#[test]
fn m96_t7_confirm_modal_after_selection_switch_preserves_other_object_preview() {
    let mut h = TestHarness::new(course_with_two_buttons());
    h.editor.selection.slide = "s1".to_owned();
    h.editor.selection.set_many(["btn1".to_owned()]);
    crate::dock::reveal(&mut h.editor, crate::dock::Panel::States);
    h.editor.ui.bottom_tab = crate::BottomTab::States;
    h.idle_frame();
    h.idle_frame();

    // Start renaming btn1's "hover" to "glow" without pressing Enter.
    let card_rect = *h
        .editor
        .ui
        .states
        .state_row_rects
        .get("hover")
        .expect("hover card rect");
    let label_pos = h
        .find_text_in("Hover", card_rect)
        .expect("hover label position");
    h.double_click_at(label_pos);
    h.idle_frame();
    assert_eq!(h.editor.ui.states.renaming_state.as_deref(), Some("hover"));
    h.press(egui::Key::A, egui::Modifiers::COMMAND);
    h.type_text("glow");
    h.idle_frame();

    // Switch selection to btn2 (which also has "hover"); flushing queues the modal for btn1.
    h.editor.selection.set_many(["btn2".to_owned()]);
    h.idle_frame();
    let req = h
        .editor
        .ui
        .states
        .pending_builtin_rename
        .as_ref()
        .expect("flushing rename should queue confirmation modal for btn1");
    assert_eq!(req.object_id, "btn1");
    assert_eq!(req.from, "hover");
    assert_eq!(req.to, "glow");

    // Simulate btn2 previewing its own "hover" state while confirming btn1's rename.
    h.editor.ui.preview_state = Some("hover".to_owned());
    assert!(h.editor.ui.states.edit_buffers.contains_key("hover"));

    let rename_pos = h.find_text_last("Rename state").expect("Rename button");
    h.click_at(rename_pos);
    h.idle_frame();

    assert!(h.editor.ui.states.pending_builtin_rename.is_none());
    let slide = h.editor.session.course.slide("s1").expect("s1");
    let (btn1, _) = slide.object("btn1").expect("btn1");
    let (btn2, _) = slide.object("btn2").expect("btn2");
    assert!(!btn1.has_state("hover"));
    assert!(btn1.has_state("glow"));
    assert!(btn2.has_state("hover"));
    assert_eq!(
        h.editor.ui.preview_state.as_deref(),
        Some("hover"),
        "confirming btn1's rename must not overwrite btn2's preview_state"
    );
    assert!(h.editor.ui.states.edit_buffers.contains_key("hover"));
    assert!(!h.editor.ui.states.edit_buffers.contains_key("glow"));
}

#[test]
fn m96_t8_drag_over_chip_shown_for_drop_targets_and_adds_state() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "c-m96-t8-chip",
            "title": "M96 T8 Chip",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "objects": [
                        {
                            "id": "item_q",
                            "frame": { "x": 40.0, "y": 40.0, "w": 80.0, "h": 60.0 },
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#224488" }
                        },
                        {
                            "id": "target_q",
                            "frame": { "x": 200.0, "y": 40.0, "w": 100.0, "h": 80.0 },
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#CCCCCC" }
                        },
                        {
                            "id": "item_f",
                            "frame": { "x": 40.0, "y": 200.0, "w": 80.0, "h": 60.0 },
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#446688" },
                            "drag": { "targets": ["target_f"] }
                        },
                        {
                            "id": "target_f",
                            "frame": { "x": 200.0, "y": 200.0, "w": 100.0, "h": 80.0 },
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#DDDDDD" }
                        },
                        {
                            "id": "plain",
                            "frame": { "x": 400.0, "y": 200.0, "w": 100.0, "h": 80.0 },
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#EEEEEE" }
                        }
                    ],
                    "question": {
                        "kind": "drag_drop",
                        "prompt": "Drag",
                        "choices": [],
                        "drag_items": [{ "item": "item_q", "target": "target_q" }],
                        "drop_targets": ["target_q"]
                    }
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let mut h = TestHarness::new(course);
    h.editor.selection.slide = "s1".to_owned();
    crate::dock::reveal(&mut h.editor, crate::dock::Panel::States);
    h.editor.ui.bottom_tab = crate::BottomTab::States;

    // Graded DragDrop target: offers Drag over, clicking adds drag_over and shows Auto badge.
    h.editor.selection.set_many(["target_q".to_owned()]);
    h.idle_frame();
    h.idle_frame();
    h.add_state_from_menu("Drag over");
    let slide = h.editor.session.course.slide("s1").expect("s1");
    let (target_q, _) = slide.object("target_q").expect("target_q");
    assert!(target_q.has_state("drag_over"));
    assert!(h.find_text_last("Auto").is_some());

    // Freeform drag.targets target: offers Drag over and adds drag_over.
    h.editor.selection.set_many(["target_f".to_owned()]);
    h.idle_frame();
    h.idle_frame();
    h.add_state_from_menu("Drag over");
    let slide = h.editor.session.course.slide("s1").expect("s1");
    let (target_f, _) = slide.object("target_f").expect("target_f");
    assert!(target_f.has_state("drag_over"));

    // Unrelated plain shape: is NOT offered Drag over.
    h.editor.selection.set_many(["plain".to_owned()]);
    h.idle_frame();
    h.idle_frame();
    h.open_add_state_menu();
    assert!(h.menu_entry("Drag over").is_none());
}

#[test]
fn states_regression_replacing_course_dismisses_builtin_rename() {
    let states = serde_json::json!([{"name":"hover"}]);
    let mut h = setup_t7_states_panel(states.clone());
    trigger_inline_rename_and_enter(&mut h, "hover", "glow");
    assert!(h.editor.ui.states.pending_builtin_rename.is_some());

    h.editor.replace_course(course_with_t7_states(states));
    h.idle_frame();
    assert!(h.editor.ui.states.pending_builtin_rename.is_none());
    assert!(h.editor.ui.states.renaming_state.is_none());
    assert!(h.editor.ui.states.rename_buffer.is_empty());
    assert!(!h.editor.modal_dialog_open());

    h.press(egui::Key::Enter, egui::Modifiers::NONE);
    h.idle_frame();
    let obj = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.object("btn1"))
        .map(|(o, _)| o)
        .expect("btn1");
    assert!(obj.has_state("hover"));
    assert!(!obj.has_state("glow"));
}

#[test]
fn states_regression_reset_properties_bound_fields_clears_rename_state() {
    let mut h = setup_t7_states_panel(serde_json::json!([{"name":"hover"}]));
    h.editor.ui.states.pending_builtin_rename = Some(crate::states::PendingBuiltinRename {
        slide_id: "s1".to_owned(),
        object_id: "btn1".to_owned(),
        from: "hover".to_owned(),
        to: "glow".to_owned(),
    });
    h.editor.ui.states.renaming_state = Some("hover".to_owned());
    h.editor.ui.states.rename_buffer = "glow".to_owned();
    h.editor.ui.states.rename_just_started = true;

    h.editor.ui.reset_properties_bound_fields();

    assert!(h.editor.ui.states.pending_builtin_rename.is_none());
    assert!(h.editor.ui.states.renaming_state.is_none());
    assert!(h.editor.ui.states.rename_buffer.is_empty());
    assert!(!h.editor.ui.states.rename_just_started);
}

fn full_states_panel() -> TestHarness {
    let states = (0..coursecraft_course::MAX_STATES_PER_OBJECT)
        .map(|i| serde_json::json!({"name":format!("custom{i}")}))
        .collect();
    let mut h = setup_t7_states_panel(serde_json::Value::Array(states));
    h.editor.enter_edit_state("s1", "btn1", "custom0");
    h.idle_frame();
    h
}

#[test]
fn states_regression_add_tile_disabled_at_limit() {
    let mut h = full_states_panel();
    let label = "+ Add state";
    let pos = h.find_text(label).expect("visible tile");
    let tip = h
        .probe_tooltip(pos)
        .unwrap_or_else(|| panic!("disabled tooltip missing for {label} at {pos:?}"));
    assert!(
        tip.contains("32"),
        "expected 32-state limit tooltip for {label}, got {tip:?}"
    );
    h.click_at(pos);
    h.idle_frame();
    assert!(h.editor.ui.last_error.is_none());
    assert!(!h.editor.ui.states.show_new_state_input);
    h.hover_at(Pos2::ZERO);
    h.idle_frame();
}

#[test]
fn states_regression_add_tile_disabled_at_limit_on_a_picture_drop_target() {
    let states: Vec<serde_json::Value> = (0..coursecraft_course::MAX_STATES_PER_OBJECT)
        .map(|i| serde_json::json!({"name": format!("custom{i}")}))
        .collect();
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "c-states-limit-img-drop",
            "title": "Limit Image Drop",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "objects": [
                        {
                            "id": "drag_item",
                            "frame": { "x": 40.0, "y": 40.0, "w": 80.0, "h": 60.0 },
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#446688" },
                            "drag": { "targets": ["img_target"] }
                        },
                        {
                            "id": "img_target",
                            "name": "Target Picture",
                            "frame": { "x": 200.0, "y": 40.0, "w": 160.0, "h": 120.0 },
                            "kind": {
                                "type": "image",
                                "src": "media/base.png",
                                "alt": "Target"
                            },
                            "states": states
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let mut h = TestHarness::new(course);
    h.editor.media.push(
        "media/base.png".to_owned(),
        std::sync::Arc::from(TINY_PNG_T6),
    );
    h.editor.selection.slide = "s1".to_owned();
    h.editor.selection.set_many(["img_target".to_owned()]);
    crate::dock::reveal(&mut h.editor, crate::dock::Panel::States);
    h.editor.ui.bottom_tab = crate::BottomTab::States;
    h.idle_frame();
    h.idle_frame();

    let label = "+ Add state";
    let pos = h.find_text_last(label).expect("visible tile");
    let tip = h
        .probe_tooltip(pos)
        .unwrap_or_else(|| panic!("disabled tooltip missing for {label} at {pos:?}"));
    assert!(
        tip.contains("32"),
        "expected 32-state limit tooltip for {label}, got {tip:?}"
    );
    let requests = h.click_at_requests(pos);
    h.idle_frame();
    assert!(h.editor.ui.last_error.is_none());
    assert!(
        !requests
            .iter()
            .any(|r| matches!(r, crate::EditorRequest::PickStatePictures { .. })),
        "clicking disabled {label} must not emit PickStatePictures, got {requests:?}"
    );
    h.hover_at(Pos2::ZERO);
    h.idle_frame();
}

#[test]
fn states_regression_failed_add_preserves_edit_state() {
    let mut h = full_states_panel();
    let obj = h.editor.session.course.slide("s1").unwrap().objects[0].clone();
    assert!(!crate::states::add_state_and_follow(
        &mut h.editor,
        "s1",
        &obj,
        "hover"
    ));
    h.idle_frame();
    assert!(
        h.editor
            .ui
            .last_error
            .as_ref()
            .unwrap()
            .0
            .contains("at most")
    );
    assert_eq!(
        h.editor.ui.editing_state.as_ref().unwrap().state_name,
        "custom0"
    );
    assert_eq!(h.editor.ui.preview_state.as_deref(), Some("custom0"));
}
