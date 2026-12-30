//! Break-it hunt M116 Area C: guided tutorials.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use coursecraft_course::{Course, QuestionKind};
use serde_json::json;

use crate::test_harness::TestHarness;
use crate::tutorials::find_lesson;

const HELLO_COURSE: &str = include_str!("../../../examples/hello-course/course.json");

fn ribbon_harness(size: (f32, f32)) -> TestHarness {
    let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    let mut h = TestHarness::new_with_size(course, size);
    h.editor
        .set_layout_prefs(&crate::dock::LayoutPrefs::default());
    h.editor.ui.show_welcome = false;
    h.editor.ui.has_loaded_course = true;
    h.idle_frame();
    h
}

fn active_step_id(h: &TestHarness) -> Option<&'static str> {
    let active = h.editor.ui.tutorials.active.as_ref()?;
    if active.finished {
        return Some("complete");
    }
    let lesson = find_lesson(active.lesson_id)?;
    let idx = crate::tutorials::first_unfulfilled_step(&h.editor, lesson, active)?;
    Some(lesson.steps[idx].id)
}

fn add_text_box(h: &mut TestHarness, text: &str) -> String {
    let slide = h.editor.selection.slide.clone();
    let res = h
        .editor
        .run(
            "object.add",
            json!({
                "slide": slide,
                "kind": { "type": "text", "text": text },
                "frame": { "x": 120.0, "y": 80.0, "w": 400.0, "h": 72.0 }
            }),
        )
        .expect("object.add text");
    res["id"].as_str().expect("object id").to_owned()
}

fn add_shape(h: &mut TestHarness) -> String {
    let slide = h.editor.selection.slide.clone();
    let res = h
        .editor
        .run(
            "object.add",
            json!({
                "slide": slide,
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#2563EB" },
                "frame": { "x": 200.0, "y": 240.0, "w": 180.0, "h": 120.0 }
            }),
        )
        .expect("object.add shape");
    res["id"].as_str().expect("object id").to_owned()
}

fn move_object(h: &mut TestHarness, id: &str, x: f32, y: f32) {
    let slide = h.editor.selection.slide.clone();
    h.editor
        .run(
            "object.set_frame",
            json!({
                "slide": slide,
                "object": id,
                "frame": { "x": x, "y": y, "w": 180.0, "h": 120.0 }
            }),
        )
        .expect("object.set_frame move");
}

fn add_entrance(h: &mut TestHarness, id: &str) {
    let slide = h.editor.selection.slide.clone();
    h.editor
        .run(
            "object.set_animation",
            json!({
                "slide": slide,
                "object": id,
                "which": "entrance",
                "animation": {
                    "effect": coursecraft_course::AnimEffect::new("fade"),
                    "duration_ms": 500
                }
            }),
        )
        .expect("object.set_animation entrance");
}

fn complete_first_slide(h: &mut TestHarness) {
    assert!(h.editor.start_tutorial("first-slide"));
    h.idle_frame();
    let _ = add_text_box(h, "Welcome");
    let shape = add_shape(h);
    h.idle_frame();
    move_object(h, &shape, 360.0, 310.0);
    add_entrance(h, &shape);
    h.idle_frame();
    assert_eq!(active_step_id(h), Some("preview-slide"));
    h.editor.open_preview();
    h.idle_frame();
    assert_eq!(active_step_id(h), Some("complete"));
    h.editor.preview = None;
    h.idle_frame();
}

#[test]
fn undo_after_completion_reopens_the_undone_step() {
    let mut h = ribbon_harness((1400.0, 900.0));
    complete_first_slide(&mut h);
    assert!(
        h.editor
            .ui
            .tutorials
            .active
            .as_ref()
            .is_some_and(|a| a.finished)
    );

    // Undo the entrance animation that completed step 5 while the completion card is up.
    h.editor.run("edit.undo", json!({})).expect("undo");
    h.idle_frame();
    h.idle_frame();
    assert_eq!(
        active_step_id(&h),
        Some("animate-visual"),
        "undoing the animation must return the lesson to step 5, not keep showing Lesson complete"
    );
    assert!(h.find_text("Step 5 of 6").is_some());
    assert!(h.find_text("Lesson complete").is_none());
}

#[test]
fn preview_whole_course_step_rejects_single_slide_preview() {
    let mut h = ribbon_harness((1400.0, 900.0));
    assert!(h.editor.start_tutorial("first-quiz"));
    h.idle_frame();
    crate::toolbar::insert_question(&mut h.editor, QuestionKind::MultipleChoice);
    h.idle_frame();
    let q_slide = h.editor.selection.slide.clone();
    let mut q = h
        .editor
        .session
        .course
        .slide(&q_slide)
        .and_then(|s| s.question.clone())
        .expect("question");
    q.prompt = "What is 2 + 2?".to_owned();
    h.editor
        .run("question.set", json!({ "slide": q_slide, "question": q }))
        .expect("prompt");
    h.idle_frame();
    let mut q = h
        .editor
        .session
        .course
        .slide(&q_slide)
        .and_then(|s| s.question.clone())
        .expect("question");
    for choice in &mut q.choices {
        choice.correct = choice.id == "b";
    }
    h.editor
        .run("question.set", json!({ "slide": q_slide, "question": q }))
        .expect("correct");
    h.idle_frame();
    let layer = h
        .editor
        .session
        .course
        .slide(&q_slide)
        .and_then(|s| s.question.as_ref())
        .and_then(|q| q.correct_layer.clone())
        .expect("layer");
    h.editor.selection.layer = Some(layer);
    h.idle_frame();
    crate::toolbar::insert_results_slide(&mut h.editor);
    h.idle_frame();
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("preview-quiz"));

    // Main Preview button opens a single-slide preview of the selected results slide.
    h.editor.open_preview();
    h.idle_frame();
    assert!(
        h.editor
            .preview
            .as_ref()
            .is_some_and(|p| p.is_partial_preview()),
        "setup: main Preview is a partial preview"
    );
    assert!(
        !h.editor.tutorials_done().contains(&"first-quiz".to_owned()),
        "single-slide preview of the results slide must not complete the 'Preview whole course' step"
    );
}

#[test]
fn button_preview_step_waits_for_layer_in_preview() {
    let mut h = ribbon_harness((1400.0, 900.0));
    assert!(h.editor.start_tutorial("button-opens-layer"));
    h.idle_frame();
    let slide = h.editor.selection.slide.clone();
    let btn = h
        .editor
        .run(
            "object.add",
            json!({
                "slide": slide,
                "kind": { "type": "button", "label": "Open note" },
                "frame": { "x": 200.0, "y": 380.0, "w": 200.0, "h": 54.0 }
            }),
        )
        .expect("button")["id"]
        .as_str()
        .expect("id")
        .to_owned();
    h.idle_frame();
    let layer = h
        .editor
        .run("layer.add", json!({ "slide": slide, "name": "Note" }))
        .expect("layer")["id"]
        .as_str()
        .expect("id")
        .to_owned();
    h.idle_frame();
    h.editor
        .run(
            "object.add",
            json!({
                "slide": slide,
                "layer": layer,
                "kind": { "type": "text", "text": "Hello" },
                "frame": { "x": 180.0, "y": 220.0, "w": 360.0, "h": 64.0 }
            }),
        )
        .expect("layer text");
    h.idle_frame();
    h.editor
        .run(
            "trigger.add",
            json!({
                "slide": slide,
                "trigger": {
                    "when": { "event": "click", "object": btn },
                    "action": { "action": "show_layer", "layer": layer.clone() }
                }
            }),
        )
        .expect("trigger");
    h.idle_frame();
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("preview-button"));

    h.editor.open_preview();
    h.idle_frame();
    h.idle_frame();
    let layer_visible = h
        .editor
        .preview
        .as_ref()
        .and_then(|p| p.state.as_ref())
        .is_some_and(|s| s.visible_layers.iter().any(|l| l == &layer));
    assert!(
        !layer_visible,
        "setup: the layer has not been opened in the preview yet"
    );
    assert!(
        !h.editor
            .tutorials_done()
            .contains(&"button-opens-layer".to_owned()),
        "opening Preview without clicking the button and showing the layer must not complete the step"
    );
}

#[test]
fn group_entrance_animation_counts_for_animate_step() {
    let mut h = ribbon_harness((1400.0, 900.0));
    assert!(h.editor.start_tutorial("first-slide"));
    h.idle_frame();
    let slide = h.editor.selection.slide.clone();
    let text = add_text_box(&mut h, "Title");
    let shape = add_shape(&mut h);
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("move-visual"));
    move_object(&mut h, &shape, 380.0, 310.0);
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("animate-visual"));

    let grouped = h
        .editor
        .run(
            "object.group",
            json!({ "slide": slide, "objects": [text, shape] }),
        )
        .expect("group objects");
    let group_id = grouped["group"].as_str().expect("group id").to_owned();
    h.editor
        .run(
            "object.set_animation",
            json!({
                "slide": slide,
                "object": group_id,
                "which": "entrance",
                "animation": {
                    "effect": coursecraft_course::AnimEffect::new("fade"),
                    "duration_ms": 500
                }
            }),
        )
        .expect("group entrance animation");
    h.idle_frame();
    h.idle_frame();
    assert_eq!(
        active_step_id(&h),
        Some("preview-slide"),
        "an entrance animation on a group that contains the shape must complete the animate step"
    );
}

#[test]
fn flat_toolbar_layout_still_points_at_lesson_controls() {
    let mut h = ribbon_harness((1280.0, 800.0));
    h.editor.set_layout_prefs(&crate::dock::LayoutPrefs {
        ribbon: false,
        docked: false,
        ..crate::dock::LayoutPrefs::default()
    });
    h.idle_frame();
    assert!(!h.editor.ribbon_shown());
    assert!(!h.editor.layout_prefs().ribbon);

    // While a lesson runs, the ribbon is shown (because lessons speak of its tabs)
    // without changing the user's saved Ribbon=off preference.
    assert!(h.editor.start_tutorial("first-slide"));
    let reqs = h.idle_frame();
    assert!(h.editor.ribbon_shown());
    assert!(h.editor.ui.ribbon.rect.is_positive());
    assert!(
        !h.editor.ui.ribbon.visible && !h.editor.layout_prefs().ribbon,
        "starting a lesson must not alter the saved ribbon=false preference (even if quitting mid-lesson)"
    );
    assert!(
        !reqs
            .iter()
            .any(|r| matches!(r, crate::EditorRequest::SaveLayout(l) if l.ribbon)),
        "must not emit SaveLayout(ribbon=true) while a lesson runs"
    );
    let active = h.editor.ui.tutorials.active.as_ref().expect("active");
    assert!(
        active.last_target_rect.is_some(),
        "while the lesson shows the ribbon, step 1 must point at the Insert tab / Text control"
    );

    // Closing the lesson brings the flat toolbar back and keeps the saved preference off.
    crate::tutorials::leave_lesson(&mut h.editor);
    h.idle_frame();
    assert!(!h.editor.ribbon_shown());
    assert_eq!(h.editor.ui.ribbon.rect, egui::Rect::NOTHING);
    assert!(!h.editor.layout_prefs().ribbon);

    // Finishing a lesson and clicking Done also restores the flat toolbar.
    complete_first_slide(&mut h);
    assert!(h.editor.ribbon_shown());
    assert!(!h.editor.layout_prefs().ribbon);
    let done_pos = h.find_text("Done").expect("Done button on completion card");
    h.click_at(done_pos);
    h.idle_frame();
    assert!(h.editor.ui.tutorials.active.is_none());
    assert!(!h.editor.ribbon_shown());
    assert_eq!(h.editor.ui.ribbon.rect, egui::Rect::NOTHING);
    assert!(!h.editor.layout_prefs().ribbon);
}

fn assert_trigger_dialog_clear(size: (f32, f32)) {
    let mut h = ribbon_harness(size);
    let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(size.0, size.1));
    assert!(h.editor.start_tutorial("button-opens-layer"));
    let slide = h.editor.selection.slide.clone();
    let btn = h
        .editor
        .run(
            "object.add",
            json!({
                "slide": slide,
                "kind": { "type": "button", "label": "Open note" },
                "frame": { "x": 200.0, "y": 380.0, "w": 200.0, "h": 54.0 }
            }),
        )
        .expect("add button")["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let layer = h
        .editor
        .run("layer.add", json!({ "slide": slide, "name": "Note" }))
        .expect("layer.add")["id"]
        .as_str()
        .expect("id")
        .to_owned();
    h.editor
        .run(
            "object.add",
            json!({
                "slide": slide,
                "layer": layer,
                "kind": { "type": "text", "text": "Hello" },
                "frame": { "x": 180.0, "y": 220.0, "w": 360.0, "h": 64.0 }
            }),
        )
        .expect("layer text");
    h.editor.selection.layer = None;
    h.editor.selection.object = Some(btn);
    h.idle_frame();
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("add-trigger"));
    crate::toolbar::insert_trigger(&mut h.editor);
    h.idle_frame();
    h.idle_frame();
    assert!(h.editor.ui.trigger_form.is_some());
    let active = h.editor.ui.tutorials.active.as_ref().expect("active");
    let card = active.last_card_rect.expect("card rect");
    let target = active.last_target_rect.expect("trigger dialog target");
    assert!(
        screen.contains_rect(card.shrink(0.5)),
        "at {size:?} card {card:?} must stay inside {screen:?}"
    );
    assert!(
        !card.intersects(target),
        "at {size:?} the tutorial card {card:?} covers the trigger dialog {target:?}"
    );
}

#[test]
fn narrow_window_card_does_not_cover_its_expected_dialog() {
    assert_trigger_dialog_clear((900.0, 600.0));
    assert_trigger_dialog_clear((1024.0, 600.0));
}

#[test]
fn narrow_windows_card_does_not_cover_check_publish_or_preview() {
    for size in [(900.0, 600.0), (1024.0, 600.0)] {
        let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(size.0, size.1));

        // 1. Check course and Publish course dialogs in publish-course.
        let mut h = ribbon_harness(size);
        assert!(h.editor.start_tutorial("publish-course"));
        h.idle_frame();
        h.editor.ui.show_validation_window = true;
        h.idle_frame();
        h.idle_frame();
        assert_eq!(active_step_id(&h), Some("fix-issue"));
        let active = h.editor.ui.tutorials.active.as_ref().expect("active");
        let card = active.last_card_rect.expect("card rect");
        let dlg = active.last_target_rect.expect("Check course rect");
        assert!(
            screen.contains_rect(card.shrink(0.5)),
            "Check course at {size:?}: card {card:?} outside {screen:?}"
        );
        assert!(
            !card.intersects(dlg),
            "Check course at {size:?}: card {card:?} covers dialog {dlg:?}"
        );

        // Fix the warning in Check course, close it, then open Publish course.
        let fix_pos = h
            .last_widgets
            .iter()
            .find(|w| {
                w.role == egui::accesskit::Role::Button
                    && w.label.as_deref() == Some("Allow clicks on base slide")
            })
            .expect("Allow clicks on base slide button")
            .bounds
            .center();
        h.click_at(fix_pos);
        h.idle_frame();
        h.editor.ui.show_validation_window = false;
        h.editor.open_publish_dialog();
        h.idle_frame();
        h.idle_frame();
        assert_eq!(active_step_id(&h), Some("choose-destination"));
        let active = h.editor.ui.tutorials.active.as_ref().expect("active");
        let card = active.last_card_rect.expect("card rect");
        let dlg = active.last_target_rect.expect("Publish course rect");
        assert!(
            screen.contains_rect(card.shrink(0.5)),
            "Publish course at {size:?}: card {card:?} outside {screen:?}"
        );
        assert!(
            !card.intersects(dlg),
            "Publish course at {size:?}: card {card:?} covers dialog {dlg:?}"
        );

        // 2. Preview window while step card is visible (button-opens-layer before click).
        let mut h = ribbon_harness(size);
        assert!(h.editor.start_tutorial("button-opens-layer"));
        let slide = h.editor.selection.slide.clone();
        let btn = h
            .editor
            .run(
                "object.add",
                json!({
                    "slide": slide,
                    "kind": { "type": "button", "label": "Open note" },
                    "frame": { "x": 200.0, "y": 380.0, "w": 200.0, "h": 54.0 }
                }),
            )
            .expect("btn")["id"]
            .as_str()
            .expect("id")
            .to_owned();
        let layer = h
            .editor
            .run("layer.add", json!({ "slide": slide, "name": "Note" }))
            .expect("layer")["id"]
            .as_str()
            .expect("id")
            .to_owned();
        h.editor
            .run(
                "object.add",
                json!({
                    "slide": slide,
                    "layer": layer,
                    "kind": { "type": "text", "text": "Hello" },
                    "frame": { "x": 180.0, "y": 220.0, "w": 360.0, "h": 64.0 }
                }),
            )
            .expect("layer text");
        h.editor
            .run(
                "trigger.add",
                json!({
                    "slide": slide,
                    "trigger": {
                        "when": { "event": "click", "object": btn },
                        "action": { "action": "show_layer", "layer": layer }
                    }
                }),
            )
            .expect("trigger");
        h.idle_frame();
        assert_eq!(active_step_id(&h), Some("preview-button"));
        h.editor.open_preview();
        h.idle_frame();
        h.idle_frame();
        let active = h.editor.ui.tutorials.active.as_ref().expect("active");
        let card = active.last_card_rect.expect("card rect in Preview");
        let preview_rect = h
            .editor
            .preview
            .as_ref()
            .and_then(|p| p.window_rect)
            .expect("Preview rect");
        assert!(
            screen.contains_rect(card.shrink(0.5)),
            "Preview at {size:?}: card {card:?} outside {screen:?}"
        );
        assert!(
            !card.intersects(preview_rect),
            "Preview at {size:?}: card {card:?} covers Preview {preview_rect:?}"
        );
    }
}

#[test]
fn skipping_steps_shows_last_card_without_checkmark() {
    let mut h = ribbon_harness((1400.0, 900.0));
    assert!(h.editor.start_tutorial("first-slide"));
    h.idle_frame();

    for _ in 0..6 {
        let skip = h.find_text("Skip step").expect("Skip step button");
        h.click_at(skip);
        h.idle_frame();
    }

    assert_eq!(active_step_id(&h), Some("complete"));
    assert!(
        h.find_text("Lesson complete").is_some(),
        "skipping to the end still shows the last card"
    );
    assert!(
        !h.editor
            .tutorials_done()
            .contains(&"first-slide".to_owned()),
        "skipping steps must not earn the lesson checkmark"
    );

    // On the Start page, the lesson must not be marked done.
    h.editor.ui.show_welcome = true;
    h.editor.ui.has_loaded_course = false;
    h.idle_frame();
    let entry = h
        .last_widgets
        .iter()
        .find(|w| {
            w.role == egui::accesskit::Role::Button
                && w.label
                    .as_deref()
                    .is_some_and(|l| l.contains("Your first slide"))
        })
        .expect("Start page tutorial entry");
    assert!(
        !entry.label.as_deref().unwrap_or("").contains("done"),
        "skipped lesson must not show a checkmark on the Start page"
    );
}

#[test]
fn first_slide_preview_requires_animated_slide() {
    let mut h = ribbon_harness((1400.0, 900.0));
    assert!(h.editor.start_tutorial("first-slide"));
    h.idle_frame();
    let slide1 = h.editor.selection.slide.clone();
    let _ = add_text_box(&mut h, "Welcome");
    let shape = add_shape(&mut h);
    h.idle_frame();
    move_object(&mut h, &shape, 360.0, 310.0);
    add_entrance(&mut h, &shape);
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("preview-slide"));

    // Add a second blank slide and preview only that second slide.
    let scene_id = h.editor.session.course.scenes[0].id.clone();
    let slide2 = h
        .editor
        .run(
            "slide.add",
            json!({ "scene": scene_id, "title": "Blank slide" }),
        )
        .expect("add slide 2")["id"]
        .as_str()
        .expect("slide 2 id")
        .to_owned();
    h.editor.selection.slide = slide1.clone();
    h.idle_frame();

    h.editor.open_preview_at(Some(&slide2));
    h.idle_frame();
    assert!(
        !h.editor
            .tutorials_done()
            .contains(&"first-slide".to_owned()),
        "previewing a slide without the animated shape must not complete first-slide"
    );
    assert_eq!(active_step_id(&h), Some("preview-slide"));
    h.editor.preview = None;
    h.idle_frame();

    // Previewing slide 1 (which has the animation) completes the lesson.
    h.editor.open_preview_at(Some(&slide1));
    h.idle_frame();
    assert!(
        h.editor
            .tutorials_done()
            .contains(&"first-slide".to_owned())
    );
    assert_eq!(active_step_id(&h), Some("complete"));
}

#[test]
fn mc_correct_choice_baseline_taken_when_converted_to_multiple_choice() {
    let mut h = ribbon_harness((1400.0, 900.0));
    assert!(h.editor.start_tutorial("first-quiz"));
    h.idle_frame();

    // Insert a True/False question first so observe_state sees the slide before it is MC.
    crate::toolbar::insert_question(&mut h.editor, QuestionKind::TrueFalse);
    let q_slide = h.editor.selection.slide.clone();
    h.idle_frame();

    // Convert that slide to MultipleChoice with a real prompt and default choice "a" correct.
    let mut q = h
        .editor
        .session
        .course
        .slide(&q_slide)
        .and_then(|s| s.question.clone())
        .expect("question");
    q.kind = QuestionKind::MultipleChoice;
    q.prompt = "Pick the right color".to_owned();
    q.choices = vec![
        coursecraft_course::Choice {
            id: "a".to_owned(),
            text: "Red".to_owned(),
            correct: true,
            points: 0,
            frame: None,
            object: None,
            feedback_layer: None,
            picture: None,
        },
        coursecraft_course::Choice {
            id: "b".to_owned(),
            text: "Blue".to_owned(),
            correct: false,
            points: 0,
            frame: None,
            object: None,
            feedback_layer: None,
            picture: None,
        },
    ];
    h.editor
        .run("question.set", json!({ "slide": q_slide, "question": q }))
        .expect("convert to MC");
    h.idle_frame();
    h.idle_frame();

    assert_eq!(
        active_step_id(&h),
        Some("mark-correct"),
        "converting a non-MC question to Multiple choice must take its baseline at conversion, not immediately mark step 3 done"
    );

    // Now pick choice "b" -> fulfills mark-correct.
    let mut q = h
        .editor
        .session
        .course
        .slide(&q_slide)
        .and_then(|s| s.question.clone())
        .expect("question");
    for choice in &mut q.choices {
        choice.correct = choice.id == "b";
    }
    h.editor
        .run("question.set", json!({ "slide": q_slide, "question": q }))
        .expect("mark b correct");
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("look-at-feedback"));
}

#[test]
fn button_label_on_layer_does_not_count_as_layer_message() {
    let mut h = ribbon_harness((1400.0, 900.0));
    assert!(h.editor.start_tutorial("button-opens-layer"));
    h.idle_frame();
    let slide = h.editor.selection.slide.clone();
    let _ = h
        .editor
        .run(
            "object.add",
            json!({
                "slide": slide,
                "kind": { "type": "button", "label": "Open note" },
                "frame": { "x": 200.0, "y": 380.0, "w": 200.0, "h": 54.0 }
            }),
        )
        .expect("base button");
    let layer = h
        .editor
        .run("layer.add", json!({ "slide": slide, "name": "Note" }))
        .expect("layer")["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let layer_btn = h
        .editor
        .run(
            "object.add",
            json!({
                "slide": slide,
                "layer": layer,
                "kind": { "type": "button", "label": "Close" },
                "frame": { "x": 180.0, "y": 220.0, "w": 160.0, "h": 48.0 }
            }),
        )
        .expect("layer button")["id"]
        .as_str()
        .expect("id")
        .to_owned();
    h.idle_frame();
    assert_eq!(
        active_step_id(&h),
        Some("write-on-layer"),
        "a button's label on a layer must not count as the message"
    );

    // Inline editing a button label on the layer must not count either.
    h.editor.ui.inline_edit = Some(crate::canvas::InlineEdit {
        slide: slide.clone(),
        object: layer_btn,
        buffer: "Dismiss".to_owned(),
        original: "Close".to_owned(),
        is_button: true,
        is_shape: false,
        cell: None,
        just_entered: false,
        live_runs: Vec::new(),
        live_paragraphs: Vec::new(),
        last_revision: h.editor.session.revision,
        state_name: None,
        extra_id: None,
    });
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("write-on-layer"));
    h.editor.ui.inline_edit = None;

    // Adding a Text Box with a message on the layer fulfills step 3.
    h.editor
        .run(
            "object.add",
            json!({
                "slide": slide,
                "layer": layer,
                "kind": { "type": "text", "text": "Here is your note." },
                "frame": { "x": 180.0, "y": 120.0, "w": 360.0, "h": 64.0 }
            }),
        )
        .expect("layer text");
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("add-trigger"));
}

#[test]
fn closed_lesson_stops_recording_and_costs_nothing_per_frame() {
    let mut h = ribbon_harness((900.0, 600.0));
    assert!(h.editor.start_tutorial("first-slide"));
    h.idle_frame();
    assert!(crate::tutorials::is_recording(&h.ctx));

    // Closing an unfinished lesson clears recording and leaves no per-frame work.
    crate::tutorials::leave_lesson(&mut h.editor);
    h.idle_frame();
    assert!(!crate::tutorials::is_recording(&h.ctx));
    assert_eq!(crate::tutorials::preview_top_reserve(&h.ctx), 0.0);
    h.idle_frame();
    assert!(!crate::tutorials::is_recording(&h.ctx));
}
