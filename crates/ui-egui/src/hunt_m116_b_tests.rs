//! Break-it hunt for M116 area B.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::dock::Panel;
use crate::test_harness::TestHarness;
use coursecraft_course::Course;
use egui::Modifiers;
use serde_json::json;

fn question_course() -> Course {
    let question = |id: &str, question: serde_json::Value| json!({ "id": id, "title": id, "objects": [], "question": question });
    let course = json!({
        "schema_version": 1,
        "id": "many",
        "title": "Many questions",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{ "id": "scene1", "title": "Scene 1", "slides": [
            question("q1", json!({
                "kind": "multiple_choice", "prompt": "First?",
                "points": 10, "attempts": 1,
                "choices": [
                    { "id": "a", "text": "Yes", "correct": true },
                    { "id": "b", "text": "No" }
                ]
            })),
            question("q2", json!({
                "kind": "multiple_choice", "prompt": "Second?",
                "points": 20, "attempts": 2,
                "choices": [
                    { "id": "a", "text": "Yes", "correct": true },
                    { "id": "b", "text": "No" }
                ]
            })),
            question("q3", json!({
                "kind": "fill_in", "prompt": "Third?",
                "points": 10, "attempts": 1, "choices": [], "accepted": ["answer"]
            }))
        ] }]
    });
    Course::from_json(&course.to_string()).expect("valid course")
}

fn text(id: &str, words: &str, x: f32, y: f32, w: f32, h: f32) -> serde_json::Value {
    json!({
        "id": id, "name": id,
        "kind": { "type": "text", "text": words, "style": { "size": 22.0 } },
        "frame": { "x": x, "y": y, "w": w, "h": h }
    })
}

fn phone_course_with(
    player: serde_json::Value,
    slide_extra: serde_json::Value,
    objects: serde_json::Value,
) -> Course {
    let mut slide = json!({
        "id": "s1",
        "title": "Slide 1",
        "duration_ms": 5000,
        "objects": objects
    });
    if let (Some(target), Some(extra)) = (slide.as_object_mut(), slide_extra.as_object()) {
        for (key, value) in extra {
            target.insert(key.clone(), value.clone());
        }
    }
    serde_json::from_value(json!({
        "schema_version": 1,
        "id": "phone-hunt",
        "title": "Phone hunt",
        "slide_size": { "w": 1280, "h": 720 },
        "player": player,
        "scenes": [{ "id": "scene1", "title": "Scene 1", "slides": [slide] }]
    }))
    .expect("valid course")
}

fn phone_harness(course: Course) -> TestHarness {
    let mut h = TestHarness::new_with_size(course, (1500.0, 1000.0));
    h.editor.ui.dock.enabled = true;
    h.editor.ui.ribbon.visible = true;
    h.editor.selection = crate::Selection::new("s1");
    for _ in 0..3 {
        h.idle_frame();
    }
    crate::panels::open_at(&mut h.editor, Panel::Phone, None);
    for _ in 0..3 {
        h.idle_frame();
    }
    h
}

#[test]
fn hunt_b_remove_question_while_editing_prompt_keeps_it_deleted() {
    let mut h = TestHarness::new(question_course());
    h.editor.selection.slide = "q1".into();
    h.show_question_panel();
    let prompt = h
        .scroll_right_panel_to("First?")
        .expect("prompt field position");
    h.click_at(prompt);
    h.idle_frame();
    h.press(egui::Key::A, Modifiers::COMMAND);
    h.type_text("Changed while deleting");
    h.idle_frame();
    let remove = h
        .scroll_right_panel_to("Remove question")
        .expect("Remove question button");
    h.click_at(remove);
    for _ in 0..3 {
        h.idle_frame();
    }
    let question = h
        .editor
        .session
        .course
        .slide("q1")
        .and_then(|slide| slide.question.as_ref())
        .map(|q| (q.kind, q.prompt.clone()));
    assert_eq!(
        question, None,
        "Remove question must leave the slide without one"
    );
}

#[test]
fn hunt_b_mixed_time_limit_toggle_keeps_existing_limits() {
    let mut course = question_course();
    course
        .slide_mut("q1")
        .and_then(|s| s.question.as_mut())
        .expect("q1")
        .time_limit_s = Some(90);
    let mut h = TestHarness::new(course);
    h.editor.selection.slide = "q1".into();
    h.editor.selection.also_slides = vec!["q2".into(), "q3".into()];
    h.show_question_panel();
    let limit = h
        .scroll_right_panel_to("Limit the time")
        .expect("Limit the time checkbox");
    h.click_at(limit);
    for _ in 0..2 {
        h.idle_frame();
    }
    let limit_of = |h: &TestHarness, id: &str| {
        h.editor
            .session
            .course
            .slide(id)
            .and_then(|s| s.question.as_ref())
            .and_then(|q| q.time_limit_s)
    };
    assert_eq!(limit_of(&h, "q1"), Some(90), "existing limit must stay");
    assert_eq!(
        limit_of(&h, "q2"),
        Some(60),
        "missing limit gets the default"
    );
    assert_eq!(
        limit_of(&h, "q3"),
        Some(60),
        "missing limit gets the default"
    );
}

#[test]
fn hunt_b_multi_field_click_away_commits_before_selecting_another_slide() {
    let mut h = TestHarness::new(question_course());
    h.editor.selection.slide = "q1".into();
    h.editor.selection.also_slides = vec!["q2".into()];
    h.show_question_panel();
    let points = h.find_text_containing(" pts").expect("mixed points field");
    h.click_at(points);
    h.idle_frame();
    h.press(egui::Key::A, Modifiers::COMMAND);
    h.type_text("77");
    h.idle_frame();
    // Click the thumbnail of q1 (selects it alone) while the field still has the typed value.
    let rect = crate::slide_thumbnail_rect(&h.editor.session.course, h.left_panel_rect(), "q1")
        .expect("q1 thumbnail");
    h.click_at(rect.center());
    for _ in 0..3 {
        h.idle_frame();
    }
    let points_of = |h: &TestHarness, id: &str| {
        h.editor
            .session
            .course
            .slide(id)
            .and_then(|s| s.question.as_ref())
            .map(|q| q.points)
    };
    assert_eq!(points_of(&h, "q1"), Some(77), "typed points should commit");
    assert_eq!(
        points_of(&h, "q2"),
        Some(77),
        "typed points should commit to all selected"
    );
}

#[test]
fn hunt_b_multi_field_typed_before_adding_slide_does_not_touch_added_slide() {
    let mut h = TestHarness::new(question_course());
    h.editor.selection.slide = "q1".into();
    h.editor.selection.also_slides = vec!["q2".into()];
    h.show_question_panel();
    let points = h.find_text_containing(" pts").expect("mixed points field");
    h.click_at(points);
    h.idle_frame();
    h.press(egui::Key::A, Modifiers::COMMAND);
    h.type_text("77");
    h.idle_frame();
    // Shift-click q3 to add it to the selection while the field has the typed value.
    let rect = crate::slide_thumbnail_rect(&h.editor.session.course, h.left_panel_rect(), "q3")
        .expect("q3 thumbnail");
    h.click_at_with(rect.center(), Modifiers::SHIFT);
    for _ in 0..3 {
        h.idle_frame();
    }
    let points_of = |h: &TestHarness, id: &str| {
        h.editor
            .session
            .course
            .slide(id)
            .and_then(|s| s.question.as_ref())
            .map(|q| q.points)
    };
    assert_eq!(points_of(&h, "q1"), Some(77), "typed points apply to q1");
    assert_eq!(points_of(&h, "q2"), Some(77), "typed points apply to q2");
    assert_eq!(
        points_of(&h, "q3"),
        Some(10),
        "q3 was selected after typing and must stay untouched"
    );
}

#[test]
fn hunt_b_phone_view_does_not_select_or_move_locked_object() {
    let mut locked = text("locked", "Locked", 80.0, 140.0, 400.0, 50.0);
    locked["locked"] = json!(true);
    let course = phone_course_with(
        json!({ "phone_layout": "column" }),
        json!({}),
        json!([
            text("a", "Alpha", 80.0, 40.0, 400.0, 50.0),
            locked,
            text("c", "Gamma", 80.0, 240.0, 400.0, 50.0)
        ]),
    );
    let mut h = phone_harness(course);
    let pos = {
        let frame = h.editor.ui.phone_view.frame().expect("frame").clone();
        let item = frame
            .items
            .iter()
            .find(|item| {
                item.owner == coursecraft_render::ItemOwner::Object("locked".into())
                    && item.opacity > 0.0
            })
            .expect("locked item");
        let picture = h.editor.ui.phone_view.picture_rect.expect("picture");
        let transform =
            coursecraft_render::SlideTransform::fit(picture, frame.size).expect("transform");
        transform.to_screen_pos(item.rect.center())
    };
    h.click_at(pos);
    for _ in 0..2 {
        h.idle_frame();
    }
    assert_eq!(
        h.editor.selection.object, None,
        "locked object must not be selected"
    );
}

#[test]
fn hunt_b_remove_question_while_editing_prompt_is_one_undo_step() {
    let mut h = TestHarness::new(question_course());
    h.editor.selection.slide = "q1".into();
    h.show_question_panel();
    let before = h.editor.session.course.clone();
    let depth = h.editor.session.undo_len();
    let prompt = h
        .scroll_right_panel_to("First?")
        .expect("prompt field position");
    h.click_at(prompt);
    h.idle_frame();
    h.press(egui::Key::A, Modifiers::COMMAND);
    h.type_text("Changed while deleting");
    h.idle_frame();
    let remove = h
        .scroll_right_panel_to("Remove question")
        .expect("Remove question button");
    h.click_at(remove);
    for _ in 0..3 {
        h.idle_frame();
    }
    assert!(
        h.editor
            .session
            .course
            .slide("q1")
            .and_then(|s| s.question.as_ref())
            .is_none()
    );
    assert_eq!(
        h.editor.session.undo_len(),
        depth + 1,
        "removing while editing must be a single undo step"
    );
    h.editor.session.undo().expect("undo");
    assert_eq!(h.editor.session.course, before);
}

#[test]
fn hunt_b_mixed_time_limit_toggle_is_one_undo_step_and_uncheck_clears_during_edit() {
    let mut course = question_course();
    course
        .slide_mut("q1")
        .and_then(|s| s.question.as_mut())
        .expect("q1")
        .time_limit_s = Some(90);
    let mut h = TestHarness::new(course);
    let before = h.editor.session.course.clone();
    let depth = h.editor.session.undo_len();
    h.editor.selection.slide = "q1".into();
    h.editor.selection.also_slides = vec!["q2".into(), "q3".into()];
    h.show_question_panel();
    let limit = h
        .scroll_right_panel_to("Limit the time")
        .expect("Limit the time checkbox");
    h.click_at(limit);
    for _ in 0..2 {
        h.idle_frame();
    }
    assert_eq!(h.editor.session.undo_len(), depth + 1, "one undo step");
    h.editor.session.undo().expect("undo");
    assert_eq!(h.editor.session.course, before);
    h.editor.session.redo().expect("redo");
    for _ in 0..2 {
        h.idle_frame();
    }
    // Edit minutes, then uncheck Limit the time without pressing Enter: limit must stay off.
    let min_field = h.find_text_containing(" min").expect("minutes field");
    h.click_at(min_field);
    h.idle_frame();
    h.press(egui::Key::A, Modifiers::COMMAND);
    h.type_text("4");
    h.idle_frame();
    let limit = h
        .scroll_right_panel_to("Limit the time")
        .expect("Limit the time checkbox");
    h.click_at(limit);
    for _ in 0..3 {
        h.idle_frame();
    }
    for id in ["q1", "q2", "q3"] {
        assert_eq!(
            h.editor
                .session
                .course
                .slide(id)
                .and_then(|s| s.question.as_ref())
                .and_then(|q| q.time_limit_s),
            None,
            "{id} time limit stays off when unchecked during edit"
        );
    }
}

#[test]
fn hunt_b_multi_field_commits_to_original_selection_across_ctrl_click_keyboard_delete_undo_and_escape()
 {
    let points_of = |h: &TestHarness, id: &str| {
        h.editor
            .session
            .course
            .slide(id)
            .and_then(|s| s.question.as_ref())
            .map(|q| q.points)
    };

    // 1. Ctrl-click to add q3 commits to [q1, q2] only.
    {
        let mut h = TestHarness::new(question_course());
        h.editor.selection.slide = "q1".into();
        h.editor.selection.also_slides = vec!["q2".into()];
        h.show_question_panel();
        let points = h.find_text_containing(" pts").expect("mixed points field");
        h.click_at(points);
        h.idle_frame();
        h.press(egui::Key::A, Modifiers::COMMAND);
        h.type_text("55");
        h.idle_frame();
        let rect = crate::slide_thumbnail_rect(&h.editor.session.course, h.left_panel_rect(), "q3")
            .expect("q3 thumbnail");
        h.click_at_with(rect.center(), Modifiers::COMMAND);
        for _ in 0..3 {
            h.idle_frame();
        }
        assert_eq!(points_of(&h, "q1"), Some(55));
        assert_eq!(points_of(&h, "q2"), Some(55));
        assert_eq!(points_of(&h, "q3"), Some(10));
    }

    // 2. Keyboard slide navigation commits to [q1, q2] only.
    {
        let mut h = TestHarness::new(question_course());
        h.editor.selection.slide = "q1".into();
        h.editor.selection.also_slides = vec!["q2".into()];
        h.show_question_panel();
        let points = h.find_text_containing(" pts").expect("mixed points field");
        h.click_at(points);
        h.idle_frame();
        h.press(egui::Key::A, Modifiers::COMMAND);
        h.type_text("66");
        h.idle_frame();
        h.editor
            .navigate_slides(crate::slides::SlideNav::Next, true);
        for _ in 0..3 {
            h.idle_frame();
        }
        assert_eq!(points_of(&h, "q1"), Some(66));
        assert_eq!(points_of(&h, "q2"), Some(66));
        assert_eq!(points_of(&h, "q3"), Some(10));
    }

    // 3. Deleting a slide commits the typed value to [q1, q2] and never touches q3.
    {
        let mut h = TestHarness::new(question_course());
        h.editor.selection.slide = "q1".into();
        h.editor.selection.also_slides = vec!["q2".into()];
        h.show_question_panel();
        let points = h.find_text_containing(" pts").expect("mixed points field");
        h.click_at(points);
        h.idle_frame();
        h.press(egui::Key::A, Modifiers::COMMAND);
        h.type_text("88");
        h.idle_frame();
        h.editor.delete_selected_slides();
        for _ in 0..3 {
            h.idle_frame();
        }
        assert_eq!(points_of(&h, "q3"), Some(10), "remaining slide untouched");
        h.editor.session.undo().expect("undo delete");
        assert_eq!(
            points_of(&h, "q1"),
            Some(88),
            "q1 had its edit before delete"
        );
        assert_eq!(
            points_of(&h, "q2"),
            Some(88),
            "q2 had its edit before delete"
        );
    }

    // 4. Undo that restores a deleted slide does not leak typed points onto the restored slide.
    {
        let mut h = TestHarness::new(question_course());
        h.editor
            .run("slide.delete", json!({ "slide": "q3" }))
            .expect("delete q3");
        h.editor.selection.slide = "q1".into();
        h.editor.selection.also_slides = vec!["q2".into()];
        h.show_question_panel();
        let points = h.find_text_containing(" pts").expect("mixed points field");
        h.click_at(points);
        h.idle_frame();
        h.press(egui::Key::A, Modifiers::COMMAND);
        h.type_text("91");
        h.idle_frame();
        h.editor.run("edit.undo", json!({})).expect("undo delete");
        for _ in 0..3 {
            h.idle_frame();
        }
        assert_eq!(points_of(&h, "q3"), Some(10), "restored q3 untouched");
    }

    // 5. Escape still cancels.
    {
        let mut h = TestHarness::new(question_course());
        h.editor.selection.slide = "q1".into();
        h.editor.selection.also_slides = vec!["q2".into()];
        h.show_question_panel();
        let depth = h.editor.session.undo_len();
        let points = h.find_text_containing(" pts").expect("mixed points field");
        h.click_at(points);
        h.idle_frame();
        h.press(egui::Key::A, Modifiers::COMMAND);
        h.type_text("44");
        h.idle_frame();
        h.press(egui::Key::Escape, Modifiers::NONE);
        for _ in 0..3 {
            h.idle_frame();
        }
        assert_eq!(points_of(&h, "q1"), Some(10));
        assert_eq!(points_of(&h, "q2"), Some(20));
        assert_eq!(h.editor.session.undo_len(), depth);
    }
}

#[test]
fn hunt_b_phone_view_disables_controls_when_locked_object_selected_from_timeline() {
    let mut locked = text("locked", "Locked", 80.0, 140.0, 400.0, 50.0);
    locked["locked"] = json!(true);
    let course = phone_course_with(
        json!({ "phone_layout": "column" }),
        json!({}),
        json!([
            text("a", "Alpha", 80.0, 40.0, 400.0, 50.0),
            locked,
            text("c", "Gamma", 80.0, 240.0, 400.0, 50.0)
        ]),
    );
    let mut h = phone_harness(course);
    h.editor.selection.object = Some("locked".into());
    for _ in 0..2 {
        h.idle_frame();
    }
    let rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Phone)
        .expect("Phone view panel");
    let before = h.editor.session.course.clone();
    for label in ["Hide on phones", "Move up", "Move down"] {
        let pos = h
            .find_text_in(label, rect)
            .unwrap_or_else(|| panic!("{label} button"));
        h.click_at(pos);
        h.idle_frame();
    }
    assert_eq!(
        h.editor.session.course, before,
        "locked object cannot be hidden or moved via Phone view controls"
    );
}

/// The middles of the number fields of the Question panel, in reading order.
fn panel_numbers(h: &TestHarness) -> Vec<egui::Pos2> {
    let mut fields: Vec<egui::Pos2> = h
        .last_widgets
        .iter()
        .filter(|w| w.role == egui::accesskit::Role::SpinButton)
        .map(|w| w.bounds.center())
        .filter(|pos| pos.x > 965.0 && pos.y < 670.0)
        .collect();
    fields.sort_by(|a, b| {
        (a.y.round(), a.x)
            .partial_cmp(&(b.y.round(), b.x))
            .expect("finite")
    });
    fields
}

/// A value typed in one field is kept when the next click goes to another field, above or
/// below it, and only the questions selected get it.
#[test]
fn typed_value_is_kept_when_clicking_from_field_to_field() {
    for (typed_in, clicked) in [(0usize, 2usize), (2, 0), (2, 1), (0, 1)] {
        let mut h = TestHarness::new(question_course());
        h.editor.selection.slide = "q1".into();
        h.editor.selection.also_slides = vec!["q2".into()];
        h.show_question_panel();
        h.idle_frame();
        let fields = panel_numbers(&h);
        assert!(fields.len() >= 3, "{fields:?}");
        h.click_at(fields[typed_in]);
        h.idle_frame();
        h.press(egui::Key::A, Modifiers::COMMAND);
        h.type_text("7");
        h.idle_frame();
        h.click_at(fields[clicked]);
        for _ in 0..3 {
            h.idle_frame();
        }
        for id in ["q1", "q2"] {
            let q = h.editor.session.course.slide(id).unwrap();
            let q = q.question.as_ref().unwrap();
            let got = [q.points, q.penalty, q.attempts][typed_in];
            assert_eq!(got, 7, "typed in {typed_in}, clicked {clicked}, {id}");
        }
        // The field clicked last is the one being typed in now, and one Undo takes back one value.
        h.press(egui::Key::A, Modifiers::COMMAND);
        h.type_text("4");
        h.press(egui::Key::Enter, Modifiers::NONE);
        h.idle_frame();
        let value = |h: &TestHarness, field: usize| {
            let slide = h.editor.session.course.slide("q2").unwrap();
            let q = slide.question.as_ref().unwrap();
            [q.points, q.penalty, q.attempts][field]
        };
        assert_eq!(value(&h, clicked), 4, "typed in {typed_in}, then {clicked}");
        h.editor.run("edit.undo", json!({}));
        assert_ne!(value(&h, clicked), 4);
        assert_eq!(value(&h, typed_in), 7);
        h.editor.run("edit.undo", json!({}));
        assert_ne!(value(&h, typed_in), 7);
        let q3 = h.editor.session.course.slide("q3").unwrap();
        assert_eq!(q3.question.as_ref().unwrap().points, 10);
    }
}

#[test]
fn typed_seconds_are_kept_when_clicking_the_minutes() {
    let mut course = question_course();
    for slide in course.scenes[0].slides.iter_mut().take(2) {
        slide.question.as_mut().unwrap().time_limit_s = Some(90);
    }
    let mut h = TestHarness::new(course);
    h.editor.selection.slide = "q1".into();
    h.editor.selection.also_slides = vec!["q2".into()];
    h.show_question_panel();
    h.idle_frame();
    let fields = panel_numbers(&h);
    assert_eq!(fields.len(), 5, "{fields:?}");
    let (minutes, seconds) = (fields[3], fields[4]);
    h.click_at(seconds);
    h.idle_frame();
    h.press(egui::Key::A, Modifiers::COMMAND);
    h.type_text("45");
    h.idle_frame();
    h.click_at(minutes);
    for _ in 0..3 {
        h.idle_frame();
    }
    for id in ["q1", "q2"] {
        let slide = h.editor.session.course.slide(id).unwrap();
        assert_eq!(
            slide.question.as_ref().unwrap().time_limit_s,
            Some(105),
            "{id}"
        );
    }
}
