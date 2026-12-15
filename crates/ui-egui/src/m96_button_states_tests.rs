//! M96 T2 UI tests: new buttons start with theme-derived states in one undo step.

use crate::PlacementTool;
use crate::test_harness::TestHarness;
use coursecraft_course::{Course, ObjectKind, default_button_states};

fn blank_course() -> Course {
    coursecraft_engine::Session::blank("Button States UI").course
}

#[test]
fn m96_t2_insert_button_adds_four_theme_states_and_undoes_in_one_step() {
    let mut h = TestHarness::new(blank_course());
    h.idle_frame();
    let slide_id = h.editor.selection.slide.clone();
    assert_eq!(
        h.editor
            .session
            .course
            .slide(&slide_id)
            .expect("slide")
            .objects
            .len(),
        0
    );

    h.editor.ui.placement_tool = Some(PlacementTool::Button);
    h.idle_frame();
    let center = h.central_panel_rect().center();
    h.click_at(center);
    h.idle_frame();
    h.idle_frame();

    let slide = h.editor.session.course.slide(&slide_id).expect("slide");
    assert_eq!(slide.objects.len(), 1);
    let obj = &slide.objects[0];
    let fill = match &obj.kind {
        ObjectKind::Button { fill, .. } => fill.clone(),
        other => panic!("expected button, got {other:?}"),
    };
    let expected = default_button_states(&h.editor.session.course.theme, &fill);
    assert_eq!(obj.states, expected);

    // Single undo removes the entire button (and its 4 states) in one step.
    h.editor.run("edit.undo", serde_json::json!({}));
    h.idle_frame();
    let slide_after_undo = h.editor.session.course.slide(&slide_id).expect("slide");
    assert!(slide_after_undo.objects.is_empty());
}

#[test]
fn m96_t2_one_click_chips_remain_for_objects_without_states() {
    let mut h = TestHarness::new(blank_course());
    h.idle_frame();
    let slide_id = h.editor.selection.slide.clone();

    // Insert a button on canvas: it gets hover, down, visited, disabled.
    h.editor.ui.placement_tool = Some(PlacementTool::Button);
    h.idle_frame();
    let center = h.central_panel_rect().center();
    h.click_at(center);
    h.idle_frame();
    h.idle_frame();

    let btn_id = h
        .editor
        .session
        .course
        .slide(&slide_id)
        .expect("slide")
        .objects[0]
        .id
        .clone();
    h.editor.selection.set_many([btn_id.clone()]);
    crate::dock::reveal(&mut h.editor, crate::dock::Panel::States);
    h.editor.ui.bottom_tab = crate::BottomTab::States;
    h.idle_frame();

    // Clicking disabled chips (+ Hover, + Down, + Visited, + Disabled) does nothing.
    for chip in ["+ Hover", "+ Down", "+ Visited", "+ Disabled"] {
        let pos = h
            .find_text(chip)
            .unwrap_or_else(|| panic!("missing chip {chip}"));
        h.click_at(pos);
        h.idle_frame();
    }
    assert_eq!(
        h.editor
            .session
            .course
            .slide(&slide_id)
            .expect("slide")
            .object(&btn_id)
            .expect("button")
            .0
            .states
            .len(),
        4
    );

    // Clicking + Selected works because Selected is not added yet.
    let sel_pos = h.find_text("+ Selected").expect("+ Selected chip");
    h.click_at(sel_pos);
    h.idle_frame();
    let btn_states = &h
        .editor
        .session
        .course
        .slide(&slide_id)
        .expect("slide")
        .object(&btn_id)
        .expect("button")
        .0
        .states;
    assert_eq!(btn_states.len(), 5);
    assert!(btn_states.iter().any(|s| s.name == "selected"));

    // Add a shape without states and verify all 5 chips are enabled for it.
    h.editor.run(
        "object.add",
        serde_json::json!({
            "slide": slide_id,
            "id": "shp1",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#D0D7DE" },
            "frame": { "x": 40.0, "y": 40.0, "w": 120.0, "h": 80.0 }
        }),
    );
    h.editor.selection.set_many(["shp1"]);
    h.idle_frame();

    for (expected_len, chip) in [
        (1, "+ Hover"),
        (2, "+ Down"),
        (3, "+ Selected"),
        (4, "+ Visited"),
        (5, "+ Disabled"),
    ] {
        let pos = h
            .find_text(chip)
            .unwrap_or_else(|| panic!("missing chip {chip}"));
        h.click_at(pos);
        h.idle_frame();
        let shp_states = &h
            .editor
            .session
            .course
            .slide(&slide_id)
            .expect("slide")
            .object("shp1")
            .expect("shape")
            .0
            .states;
        assert_eq!(shp_states.len(), expected_len);
    }
}

#[test]
fn m96_t3_selection_group_adds_selected_and_plays_radio() {
    let mut h = TestHarness::new(blank_course());
    h.idle_frame();
    let slide_id = h.editor.selection.slide.clone();

    for (id, y) in [("b1", 40.0), ("b2", 110.0)] {
        h.editor.run(
            "object.add",
            serde_json::json!({
                "slide": slide_id,
                "id": id,
                "kind": { "type": "button", "label": id },
                "frame": { "x": 40.0, "y": y, "w": 160.0, "h": 48.0 }
            }),
        );
    }

    h.editor.run(
        "object.set_button_set",
        serde_json::json!({
            "slide": slide_id,
            "objects": ["b1", "b2"],
            "button_set": "choice"
        }),
    );
    h.idle_frame();

    let slide = h.editor.session.course.slide(&slide_id).expect("slide");
    for id in ["b1", "b2"] {
        let obj = slide.object(id).expect("button").0;
        assert_eq!(obj.button_set.as_deref(), Some("choice"));
        assert!(obj.states.iter().any(|s| s.name == "selected"));
    }

    let mut player = coursecraft_logic::Player::new(&h.editor.session.course).expect("player");
    player.handle(&coursecraft_logic::Input::Start);
    player.handle(&coursecraft_logic::Input::Click {
        object: "b1".to_owned(),
    });
    assert_eq!(player.object_state("b1"), Some("selected"));
    assert_eq!(player.object_state("b2"), Some("normal"));

    player.handle(&coursecraft_logic::Input::Click {
        object: "b2".to_owned(),
    });
    assert_eq!(player.object_state("b2"), Some("selected"));
    assert_eq!(player.object_state("b1"), Some("normal"));
}
