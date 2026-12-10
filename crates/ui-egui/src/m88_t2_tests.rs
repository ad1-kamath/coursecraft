//! M88 T2: close project, the scene combo and its mouse wheel.

use crate::slides::{scene_step, wheel_scene_step};
use crate::test_harness::TestHarness;
use crate::{Editor, EditorRequest};
use coursecraft_course::Course;
use coursecraft_engine::Session;
use egui::{Key, Modifiers};

fn three_scenes() -> Course {
    let mut h = Editor::new(Session::blank("Three").course);
    for title in ["Beta", "Gamma"] {
        let scene = h
            .run("scene.add", serde_json::json!({ "title": title }))
            .expect("scene.add")["id"]
            .clone();
        h.run(
            "slide.add",
            serde_json::json!({ "scene": scene, "title": format!("{title} slide") }),
        )
        .expect("slide.add");
    }
    h.session.course.clone()
}

fn harness() -> TestHarness {
    let mut h = TestHarness::new_with_size(three_scenes(), (1600.0, 900.0));
    h.editor.set_file_ops_available(true);
    for _ in 0..3 {
        h.idle_frame();
    }
    h
}

#[test]
fn scene_step_clamps_at_both_ends() {
    assert_eq!(scene_step(3, Some(0), -1), Some(0));
    assert_eq!(scene_step(3, Some(0), 1), Some(1));
    assert_eq!(scene_step(3, Some(2), 1), Some(2));
    assert_eq!(scene_step(3, None, 1), Some(0));
    assert_eq!(scene_step(3, None, -1), Some(2));
    assert_eq!(scene_step(0, None, 1), None);
}

#[test]
fn one_notch_is_one_step_and_small_travel_waits() {
    let mut acc = 0.0;
    assert_eq!(wheel_scene_step(&mut acc, 15.0), 0);
    assert_eq!(wheel_scene_step(&mut acc, 30.0), -1);
    assert_eq!(wheel_scene_step(&mut acc, -40.0), 0);
    assert_eq!(wheel_scene_step(&mut acc, -40.0), 1);
    assert_eq!(wheel_scene_step(&mut acc, f32::NAN), 0);
}

fn scene_of_selected(h: &TestHarness) -> String {
    crate::slides::scene_of_slide(&h.editor.session.course, &h.editor.selection.slide)
        .map(|s| s.title.clone())
        .unwrap_or_default()
}

#[test]
fn select_scene_selects_its_first_slide() {
    let mut h = harness();
    let id = h.editor.session.course.scenes[1].id.clone();
    h.editor.select_scene(&id);
    assert_eq!(scene_of_selected(&h), "Beta");
    h.editor.step_scene(1);
    assert_eq!(scene_of_selected(&h), "Gamma");
    h.editor.step_scene(1);
    assert_eq!(scene_of_selected(&h), "Gamma");
}

#[test]
fn combo_choice_and_wheel_switch_scenes() {
    let mut h = harness();
    let combo = h
        .find_text_in("Scene 1", h.left_panel_rect())
        .or_else(|| {
            let first = h.editor.session.course.scenes[0].title.clone();
            h.find_text_in(&first, h.left_panel_rect())
        })
        .expect("combo shows the current scene");
    h.scroll_over(combo, -50.0);
    assert_eq!(
        scene_of_selected(&h),
        "Beta",
        "wheel down steps to the next scene"
    );
    h.scroll_over(combo, 50.0);
    h.scroll_over(combo, 50.0);
    assert_eq!(
        scene_of_selected(&h),
        h.editor.session.course.scenes[0].title,
        "wheel up steps back, clamped at the first scene"
    );
}

#[test]
fn fixa_wheel_over_the_combo_is_ignored_while_a_dialog_is_open() {
    let mut h = harness();
    let first = h.editor.session.course.scenes[0].title.clone();
    let combo = h
        .find_text_in(&first, h.left_panel_rect())
        .expect("combo shows the current scene");
    h.editor.ui.show_course_settings_window = true;
    h.scroll_over(combo, -50.0);
    assert_eq!(scene_of_selected(&h), first, "a dialog is open: no switch");
}

#[test]
fn single_scene_has_no_combo() {
    let course = Session::blank("One").course;
    assert!(!crate::slides::scene_combo_shown(&course));
}

#[test]
fn close_project_shows_the_start_page_with_no_course() {
    let mut h = harness();
    h.editor.close_project(Session::blank("Untitled").course);
    h.idle_frame();
    assert!(h.editor.ui.show_welcome);
    assert!(!h.editor.ui.has_loaded_course);
    for _ in 0..3 {
        h.idle_frame();
    }
}

#[test]
fn ctrl_w_asks_to_close_but_not_on_the_start_page() {
    let key = |h: &mut TestHarness| {
        h.frame(vec![egui::Event::Key {
            key: Key::W,
            physical_key: Some(Key::W),
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        }])
    };
    let mut h = harness();
    let requests = key(&mut h);
    assert!(requests.contains(&EditorRequest::Close), "{requests:?}");
    h.editor.close_project(Session::blank("Untitled").course);
    h.idle_frame();
    let requests = key(&mut h);
    assert!(!requests.contains(&EditorRequest::Close), "{requests:?}");
}

#[test]
fn file_page_close_entry_sends_close() {
    let mut h = harness();
    h.editor.ui.ribbon.visible = true;
    h.idle_frame();
    let file = h.find_text("File").expect("File tab");
    h.click_at(file);
    h.idle_frame();
    let close = h.find_text("Close").expect("Close entry");
    let requests = h.click_at_requests(close);
    assert!(requests.contains(&EditorRequest::Close), "{requests:?}");
}
