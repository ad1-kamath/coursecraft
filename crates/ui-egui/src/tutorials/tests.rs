//! Harness tests for guided tutorials (`Your first slide`).

use coursecraft_course::{Course, ObjectKind};
use egui::{Event, Rect, pos2, vec2};
use serde_json::json;

use super::card::{ArrowSide, place_card};
use super::{LESSONS, find_lesson};
use crate::EditorRequest;
use crate::test_harness::TestHarness;

const HELLO_COURSE: &str = include_str!("../../../../examples/hello-course/course.json");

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

fn click_text(h: &mut TestHarness, label: &str) -> bool {
    let Some(pos) = h.find_text(label) else {
        return false;
    };
    h.click_at(pos);
    true
}

fn active_step_id(h: &TestHarness) -> Option<&'static str> {
    let active = h.editor.ui.tutorials.active.as_ref()?;
    if active.finished {
        return Some("complete");
    }
    let lesson = find_lesson(active.lesson_id)?;
    let idx = super::first_unfulfilled_step(&h.editor, lesson, active)?;
    Some(lesson.steps[idx].id)
}

fn current_slide_id(h: &TestHarness) -> String {
    h.editor.selection.slide.clone()
}

fn add_text_box(h: &mut TestHarness, text: &str) -> String {
    let slide = current_slide_id(h);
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
    let slide = current_slide_id(h);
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
    let slide = current_slide_id(h);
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
    let slide = current_slide_id(h);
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

fn start_first_slide_via_help_menu(h: &mut TestHarness) -> Option<String> {
    assert!(click_text(h, "Help"), "Help tab should be clickable");
    h.idle_frame();
    assert!(
        click_text(h, "Tutorials"),
        "Tutorials button should be on Help tab"
    );
    h.idle_frame();
    assert!(h.editor.ui.tutorials.show_picker);

    let center = h
        .last_widgets
        .iter()
        .find(|w| {
            w.role == egui::accesskit::Role::Button
                && w.label
                    .as_deref()
                    .is_some_and(|l| l.contains("Your first slide"))
        })
        .expect("Your first slide button in picker")
        .bounds
        .center();
    h.click_at_requests(center).into_iter().find_map(|r| {
        if let EditorRequest::StartTutorial(id) = r {
            Some(id)
        } else {
            None
        }
    })
}

fn type_inline_title(h: &mut TestHarness, text_id: &str, text: &str) {
    h.editor.ui.inline_edit = Some(crate::canvas::InlineEdit {
        slide: current_slide_id(h),
        object: text_id.to_owned(),
        buffer: text.to_owned(),
        original: String::new(),
        is_button: false,
        is_shape: false,
        cell: None,
        just_entered: false,
        live_runs: Vec::new(),
        live_paragraphs: Vec::new(),
        last_revision: h.editor.session.revision,
        state_name: None,
        extra_id: None,
    });
}

#[test]
fn first_slide_full_playthrough() {
    let mut h = ribbon_harness((1400.0, 900.0));
    let original_title = h.editor.session.course.title.clone();

    let started_req = start_first_slide_via_help_menu(&mut h);
    assert_eq!(started_req.as_deref(), Some("first-slide"));
    assert!(h.editor.start_tutorial("first-slide"));
    h.idle_frame();

    // Verify practice course is separate from the user's course.
    assert_ne!(h.editor.session.course.title, original_title);
    assert!(h.editor.session.course.title.contains("Your first slide"));

    // Step 1: add-title (on Help tab, so card falls back to pointing at Insert tab).
    assert_eq!(active_step_id(&h), Some("add-title"));
    assert!(h.find_text("Step 1 of 6").is_some());
    assert!(
        h.editor
            .ui
            .tutorials
            .active
            .as_ref()
            .and_then(|a| a.last_target_rect)
            .is_some(),
        "step 1 must resolve target rect (Insert tab fallback)"
    );

    // Open Insert tab -> target rect now resolves to Text Box button.
    h.editor.ui.ribbon.tab = "insert";
    h.idle_frame();
    assert!(
        h.editor
            .ui
            .tutorials
            .active
            .as_ref()
            .and_then(|a| a.last_target_rect)
            .is_some()
    );

    // Add an empty text box -> advances automatically to step 2.
    let text_id = add_text_box(&mut h, "");
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("type-title"));
    assert!(h.find_text("Step 2 of 6").is_some());

    // Start typing inline without committing -> advances immediately without stealing focus.
    type_inline_title(&mut h, &text_id, "Welcome");
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("add-visual"));
    assert!(h.find_text("Step 3 of 6").is_some());

    // Commit text and clear inline_edit.
    let slide = current_slide_id(&h);
    h.editor.ui.inline_edit = None;
    h.editor
        .run(
            "object.update",
            json!({
                "slide": slide,
                "object": text_id,
                "kind": { "type": "text", "text": "Welcome" }
            }),
        )
        .expect("commit title text");

    // Step 3: insert a shape -> advances to step 4.
    let shape_id = add_shape(&mut h);
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("move-visual"));
    assert!(h.find_text("Step 4 of 6").is_some());

    // Step 4: move the shape -> advances to step 5.
    move_object(&mut h, &shape_id, 360.0, 310.0);
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("animate-visual"));
    assert!(h.find_text("Step 5 of 6").is_some());

    // Step 5: add an entrance animation -> advances to step 6.
    h.editor.selection.object = Some(shape_id.clone());
    h.editor.ui.ribbon.tab = "animations";
    h.idle_frame();
    add_entrance(&mut h, &shape_id);
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("preview-slide"));
    assert!(h.find_text("Step 6 of 6").is_some());

    // Step 6: open Preview -> marks lesson completed!
    h.editor.open_preview();
    h.idle_frame();
    assert!(
        h.editor
            .tutorials_done()
            .contains(&"first-slide".to_owned())
    );
    assert_eq!(active_step_id(&h), Some("complete"));

    // Close Preview -> completion card appears, clicking Done leaves practice course open.
    h.editor.preview = None;
    h.idle_frame();
    assert!(h.find_text("Lesson complete").is_some());
    assert!(click_text(&mut h, "Done"));
    h.idle_frame();
    assert!(h.editor.ui.tutorials.active.is_none());
    assert!(
        h.editor
            .session
            .course
            .slide(&current_slide_id(&h))
            .is_some_and(|s| {
                s.objects
                    .iter()
                    .any(|o| matches!(o.kind, ObjectKind::Shape { .. }))
            }),
        "practice course must stay open after leaving tutorial"
    );
}

#[test]
fn steps_in_wrong_order_skip_completed() {
    let mut h = ribbon_harness((1400.0, 900.0));
    assert!(h.editor.start_tutorial("first-slide"));
    h.idle_frame();

    // Do steps 3, 4, and 5 BEFORE steps 1 and 2.
    let shape_id = add_shape(&mut h);
    h.idle_frame(); // record initial frame
    move_object(&mut h, &shape_id, 420.0, 320.0);
    add_entrance(&mut h, &shape_id);
    h.idle_frame();

    // Still waiting for step 1 (title text).
    assert_eq!(active_step_id(&h), Some("add-title"));

    // Now add title text and type in it -> should jump straight over 3, 4, 5 to Preview!
    let _ = add_text_box(&mut h, "Hello world");
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("preview-slide"));
    assert!(h.find_text("Step 6 of 6").is_some());
}

#[test]
fn deleting_object_returns_to_unfulfilled_step() {
    let mut h = ribbon_harness((1400.0, 900.0));
    assert!(h.editor.start_tutorial("first-slide"));
    h.idle_frame();

    let _ = add_text_box(&mut h, "My Title");
    let shape_id = add_shape(&mut h);
    h.idle_frame();
    move_object(&mut h, &shape_id, 380.0, 290.0);
    add_entrance(&mut h, &shape_id);
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("preview-slide"));

    // Delete the shape -> lesson must automatically go back to step 3 (add-visual).
    let slide = current_slide_id(&h);
    h.editor
        .run(
            "object.delete",
            json!({ "slide": slide, "object": shape_id }),
        )
        .expect("delete shape");
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("add-visual"));
    assert!(h.find_text("Step 3 of 6").is_some());

    // Undo restores the shape (with its moved spot and animation) -> back to step 6!
    let _ = h.editor.session.undo();
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("preview-slide"));

    // Adding and switching to an empty second slide must not strand the lesson:
    // it returns to step 1 on the empty slide, and switching back returns to step 6.
    let first_slide = current_slide_id(&h);
    let scene_id = h.editor.session.course.scenes[0].id.clone();
    let res = h
        .editor
        .run(
            "slide.add",
            json!({ "scene": scene_id, "title": "Slide 2" }),
        )
        .expect("add slide 2");
    let second_slide = res["id"].as_str().expect("slide 2 id").to_owned();
    h.editor.selection.slide = second_slide;
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("add-title"));
    assert!(h.find_text("Step 1 of 6").is_some());

    h.editor.selection.slide = first_slide;
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("preview-slide"));
    assert!(h.find_text("Step 6 of 6").is_some());
}

#[test]
fn narrow_window_900x600_keeps_card_on_screen_and_off_target() {
    let mut h = ribbon_harness((900.0, 600.0));
    assert!(h.editor.start_tutorial("first-slide"));
    let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 600.0));

    let check_bounds = |h: &TestHarness, step_name: &str| {
        let active = h.editor.ui.tutorials.active.as_ref().expect("active");
        let card = active.last_card_rect.expect("card rect");
        assert!(
            screen.contains_rect(card.shrink(0.5)),
            "{step_name}: card {card:?} must stay inside 900x600 {screen:?}"
        );
        if let Some(target) = active.last_target_rect {
            assert!(
                !card.intersects(target),
                "{step_name}: card {card:?} must not cover target {target:?}"
            );
        }
    };

    // Step 1 on Insert tab
    h.editor.ui.ribbon.tab = "insert";
    h.idle_frame();
    check_bounds(&h, "add-title");

    // Step 2
    let _ = add_text_box(&mut h, "");
    h.idle_frame();
    check_bounds(&h, "type-title");

    // Step 3
    let slide = current_slide_id(&h);
    let text_id = h
        .editor
        .session
        .course
        .slide(&slide)
        .expect("slide")
        .objects[0]
        .id
        .clone();
    h.editor
        .run(
            "object.update",
            json!({
                "slide": slide,
                "object": text_id,
                "kind": { "type": "text", "text": "Title" }
            }),
        )
        .expect("set title");
    h.idle_frame();
    check_bounds(&h, "add-visual");

    // Step 4
    let shape_id = add_shape(&mut h);
    h.idle_frame();
    check_bounds(&h, "move-visual");

    // Step 5
    move_object(&mut h, &shape_id, 360.0, 310.0);
    h.editor.selection.object = Some(shape_id.clone());
    h.editor.ui.ribbon.tab = "animations";
    h.idle_frame();
    check_bounds(&h, "animate-visual");

    // Step 6
    add_entrance(&mut h, &shape_id);
    h.idle_frame();
    check_bounds(&h, "preview-slide");
}

#[test]
fn rtl_mirrors_card_and_stays_on_screen() {
    // Pure placement mirroring check: trailing edge is right in LTR, left in RTL.
    let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 720.0));
    let card_size = vec2(300.0, 148.0);
    let (ltr_pos, _) = place_card(screen, card_size, None, &[], false);
    let (rtl_pos, _) = place_card(screen, card_size, None, &[], true);
    assert!(
        ltr_pos.x > screen.center().x,
        "LTR fallback should sit at right edge, got {ltr_pos:?}"
    );
    assert!(
        rtl_pos.x < screen.center().x,
        "RTL fallback should sit at left edge, got {rtl_pos:?}"
    );

    // With a target in the middle, trailing arrow points left in LTR and right in RTL.
    let target = Rect::from_min_size(pos2(590.0, 300.0), vec2(100.0, 80.0));
    let side_ltr = place_card(
        screen,
        card_size,
        Some(target),
        &[
            Rect::from_min_size(pos2(0.0, 380.0), vec2(1280.0, 340.0)),
            Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 300.0)),
        ],
        false,
    );
    let side_rtl = place_card(
        screen,
        card_size,
        Some(target),
        &[
            Rect::from_min_size(pos2(0.0, 380.0), vec2(1280.0, 340.0)),
            Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 300.0)),
        ],
        true,
    );
    assert_eq!(side_ltr.1, ArrowSide::Left);
    assert_eq!(side_rtl.1, ArrowSide::Right);

    // Full harness run in Arabic (RTL).
    let mut h = ribbon_harness((1100.0, 720.0));
    h.editor.set_language("ar");
    assert!(h.editor.start_tutorial("first-slide"));
    h.idle_frame();
    let active = h.editor.ui.tutorials.active.as_ref().expect("active");
    let card = active.last_card_rect.expect("card rect in RTL");
    assert!(
        Rect::from_min_size(pos2(0.0, 0.0), vec2(1100.0, 720.0)).contains_rect(card.shrink(0.5)),
        "RTL card {card:?} must stay on screen"
    );
    if let Some(target) = active.last_target_rect {
        assert!(
            !card.intersects(target),
            "RTL card {card:?} must not cover target {target:?}"
        );
    }
    // Restore English so global locale state is clean for parallel tests.
    h.editor.set_language("en");
}

#[test]
fn card_waits_when_other_dialog_open() {
    let mut h = ribbon_harness((1280.0, 800.0));
    assert!(h.editor.start_tutorial("first-slide"));
    h.idle_frame();
    assert!(h.find_text("Step 1 of 6").is_some());

    // Open an unrelated dialog (About). Card must wait and not render over it.
    h.editor.ui.show_about = true;
    h.idle_frame();
    assert!(
        h.find_text("Step 1 of 6").is_none(),
        "card must wait while another dialog is open"
    );

    // Close About -> card returns.
    h.editor.ui.show_about = false;
    h.idle_frame();
    assert!(h.find_text("Step 1 of 6").is_some());
}

#[test]
fn back_skip_and_close_work() {
    let mut h = ribbon_harness((1280.0, 800.0));
    assert!(h.editor.start_tutorial("first-slide"));
    h.idle_frame();
    assert!(h.find_text("Step 1 of 6").is_some());

    assert!(click_text(&mut h, "Skip step"));
    h.idle_frame();
    assert!(h.find_text("Step 2 of 6").is_some());

    assert!(click_text(&mut h, "Back"));
    h.idle_frame();
    assert!(h.find_text("Step 1 of 6").is_some());

    // Close button leaves the tutorial without asking and keeps the practice course open.
    let pos = h
        .last_widgets
        .iter()
        .find(|w| {
            w.role == egui::accesskit::Role::Button && w.label.as_deref() == Some("Close tutorial")
        })
        .expect("Close tutorial button")
        .bounds
        .center();
    h.click_at(pos);
    h.idle_frame();
    assert!(h.editor.ui.tutorials.active.is_none());
    assert!(h.editor.session.course.title.contains("Your first slide"));
}

#[test]
fn start_page_lists_tutorials_with_checkmark_when_done() {
    assert!(!LESSONS.is_empty());
    let mut h = ribbon_harness((1280.0, 900.0));
    h.editor.ui.show_welcome = true;
    h.editor.ui.has_loaded_course = false;
    h.idle_frame();

    let not_done = h
        .last_widgets
        .iter()
        .find(|w| {
            w.role == egui::accesskit::Role::Button
                && w.label
                    .as_deref()
                    .is_some_and(|l| l.contains("Your first slide") && l.contains("3 min"))
        })
        .expect("Start page tutorial entry");
    assert!(
        !not_done.label.as_deref().unwrap_or("").contains("done"),
        "should not be marked done yet"
    );

    h.editor.set_tutorials_done(vec!["first-slide".to_owned()]);
    h.idle_frame();
    let done = h
        .last_widgets
        .iter()
        .find(|w| {
            w.role == egui::accesskit::Role::Button
                && w.label
                    .as_deref()
                    .is_some_and(|l| l.contains("Your first slide") && l.contains("done"))
        })
        .expect("Start page completed tutorial entry");
    assert!(done.bounds.is_positive());

    // Keyboard tabbing shouldn't crash; unused import guard.
    let _ = Event::PointerGone;
}

#[test]
fn replace_course_ends_active_tutorial() {
    let mut h = ribbon_harness((1280.0, 800.0));
    assert!(h.editor.start_tutorial("first-slide"));
    h.idle_frame();
    assert!(h.editor.ui.tutorials.active.is_some());

    // Opening another course must end the tutorial so it never runs on a user's course.
    let user_course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    h.editor.replace_course(user_course);
    h.idle_frame();
    assert!(
        h.editor.ui.tutorials.active.is_none(),
        "replacing the course must end any active tutorial"
    );
    assert!(
        h.find_text("Step 1 of 6").is_none(),
        "tutorial card must not appear on the newly opened course"
    );
}

#[test]
fn step_3_shape_popup_sits_above_tutorial_card() {
    let mut h = ribbon_harness((1400.0, 900.0));
    assert!(h.editor.start_tutorial("first-slide"));
    let _ = add_text_box(&mut h, "My Title");
    h.editor.ui.ribbon.tab = "insert";
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("add-visual"));

    // The tutorial card itself sits on Order::Middle (below Foreground popups) so it
    // never covers or blocks the Shapes menu that opens directly under the Shape button.
    let skip_pos = h.find_text("Skip step").expect("Skip step button");
    let card_id = egui::Id::unique("coursecraft_tutorial_card");
    let card_layer = h.ctx.layer_id_at(skip_pos);
    assert_eq!(
        card_layer,
        Some(egui::LayerId::new(egui::Order::Middle, card_id)),
        "tutorial card must sit on Order::Middle so Foreground ribbon popups paint above it"
    );

    // Click the Shape button on the Insert ribbon tab to open the shapes popup.
    assert!(
        click_text(&mut h, "Shape"),
        "Shape button should be clickable on Insert tab"
    );
    h.idle_frame();
    assert!(
        egui::Popup::is_any_open(&h.ctx),
        "Shape popup menu should open"
    );
}

#[test]
fn unrelated_dialog_on_preview_step_and_command_search_pause_card() {
    let mut h = ribbon_harness((1280.0, 800.0));
    assert!(h.editor.start_tutorial("first-slide"));
    let _ = add_text_box(&mut h, "Title");
    let shape_id = add_shape(&mut h);
    h.idle_frame();
    move_object(&mut h, &shape_id, 420.0, 320.0);
    add_entrance(&mut h, &shape_id);
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("preview-slide"));
    assert!(h.find_text("Step 6 of 6").is_some());

    // Step 6 has expected_dialog = Some("preview"), NOT About.
    // Opening About must pause the tutorial card.
    h.editor.ui.show_about = true;
    h.idle_frame();
    assert!(
        h.find_text("Step 6 of 6").is_none(),
        "card must wait on step 6 when an unrelated dialog (About) is open"
    );
    h.editor.ui.show_about = false;
    h.idle_frame();
    assert!(h.find_text("Step 6 of 6").is_some());

    // Command Search is an overlay dialog; the tutorial card must wait while it is open.
    h.editor.ui.command_search.open_fresh();
    h.idle_frame();
    assert!(
        h.find_text("Step 6 of 6").is_none(),
        "card must wait while Command Search is open"
    );
    h.editor.ui.command_search.close();
    h.idle_frame();
    assert!(h.find_text("Step 6 of 6").is_some());
}

#[test]
fn tutorials_picker_counts_as_modal_dialog() {
    let mut h = ribbon_harness((1280.0, 800.0));
    assert!(!h.editor.modal_dialog_open());
    h.editor.open_tutorials_picker();
    h.idle_frame();
    assert!(
        h.editor.modal_dialog_open(),
        "Tutorials picker dialog must block global shortcuts via modal_dialog_open()"
    );
}

#[test]
fn shrunk_group_targets_group_button_not_already_open_tab() {
    // At 720px wide on the Animations tab, Entrance Animations shrinks into a group button.
    let mut h = ribbon_harness((720.0, 600.0));
    assert!(h.editor.start_tutorial("first-slide"));
    let _ = add_text_box(&mut h, "Title");
    let shape_id = add_shape(&mut h);
    h.idle_frame();
    move_object(&mut h, &shape_id, 420.0, 320.0);
    h.editor.selection.object = Some(shape_id);
    h.editor.ui.ribbon.tab = "animations";
    h.idle_frame();
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("animate-visual"));

    let target = h
        .editor
        .ui
        .tutorials
        .active
        .as_ref()
        .and_then(|a| a.last_target_rect)
        .expect("step 5 should resolve target rect");
    // The ribbon tab strip is at the very top (~0..32px). When Animations is ALREADY
    // open, the target must point into the ribbon body (either the gallery or its shrunk
    // group button), not back up at the tab strip.
    assert!(
        target.min.y >= 26.0,
        "when Animations tab is already active, target {target:?} must point at the control or shrunk group button in the ribbon body, not the tab strip"
    );
}

#[test]
fn target_resolution_handles_course_map_undocked_panels_and_dialogs() {
    let mut h = ribbon_harness((1280.0, 800.0));
    assert!(h.editor.start_tutorial("first-slide"));
    let _ = add_text_box(&mut h, "");
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("type-title"));

    // In Course Map, the slide canvas is not drawn; CanvasObject must not highlight a
    // stale phantom rect from before entering Course Map.
    h.editor.ui.story_view = true;
    h.idle_frame();
    let target_in_map = h
        .editor
        .ui
        .tutorials
        .active
        .as_ref()
        .and_then(|a| a.last_target_rect);
    assert!(
        target_in_map.is_none(),
        "CanvasObject must not point at stale last_slide_rect in Course Map, got {target_in_map:?}"
    );
    h.editor.ui.story_view = false;
    h.idle_frame();

    // Target::Dialog("preview") must resolve to the preview window rect while Preview is open.
    h.editor.open_preview();
    h.idle_frame();
    let rects = super::read_rects(&h.ctx);
    let resolved_preview =
        super::resolve_target(&h.editor, &h.ctx, super::Target::Dialog("preview"), &rects);
    assert!(
        resolved_preview.is_some(),
        "Target::Dialog(\"preview\") must resolve while Preview is open"
    );
    h.editor.preview = None;
    h.idle_frame();

    // Target::Dialog("Shapes") must resolve while the Shapes dialog is open.
    h.editor.ui.show_shape_gallery_window = true;
    h.idle_frame();
    let rects = super::read_rects(&h.ctx);
    let resolved_shapes =
        super::resolve_target(&h.editor, &h.ctx, super::Target::Dialog("Shapes"), &rects);
    assert!(
        resolved_shapes.is_some(),
        "Target::Dialog(\"Shapes\") must resolve while Shapes dialog is open"
    );
    h.editor.ui.show_shape_gallery_window = false;
    h.idle_frame();

    // Target::Panel must not return a stale dock rect after docking is turned off and panel collapsed.
    h.editor.ui.dock.enabled = false;
    h.editor.ui.dock.collapsed.left = true;
    h.editor.ui.ribbon.tab = "view";
    h.idle_frame();
    let rects = super::read_rects(&h.ctx);
    let slides_target = super::resolve_target(
        &h.editor,
        &h.ctx,
        super::Target::Panel(crate::dock::Panel::Slides),
        &rects,
    )
    .expect("closed Slides panel should fall back to View > More panels");
    assert!(
        slides_target.max.y < 160.0,
        "collapsed undocked Slides panel must point at View ribbon, not stale dock rect {slides_target:?}"
    );
}

#[test]
fn step_2_accepts_rich_text_runs_and_step_6_text_is_direction_neutral() {
    let mut h = ribbon_harness((1280.0, 800.0));
    assert!(h.editor.start_tutorial("first-slide"));
    let slide = current_slide_id(&h);
    h.editor
        .run(
            "object.add",
            json!({
                "slide": slide,
                "kind": {
                    "type": "text",
                    "text": "",
                    "runs": [{ "text": "Styled Title" }]
                },
                "frame": { "x": 120.0, "y": 80.0, "w": 400.0, "h": 72.0 }
            }),
        )
        .expect("object.add rich text");
    h.idle_frame();
    assert_eq!(
        active_step_id(&h),
        Some("add-visual"),
        "non-empty rich text runs must fulfill type-title"
    );

    let lesson = find_lesson("first-slide").expect("first-slide");
    let step6_text = (lesson.steps[5].text)();
    assert!(
        !step6_text.to_ascii_lowercase().contains("top right"),
        "step 6 instruction must not say 'top right' because Preview sits on the top left in RTL: {step6_text}"
    );
}

#[test]
fn place_card_uses_top_leading_corner_when_other_corners_blocked() {
    let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 600.0));
    let card_size = vec2(260.0, 140.0);
    // Target covers the middle and right-hand areas; bottom-left is also blocked by a dialog.
    let target = Rect::from_min_size(pos2(300.0, 20.0), vec2(590.0, 560.0));
    let avoid = [Rect::from_min_size(pos2(0.0, 220.0), vec2(300.0, 380.0))];
    let (pos, _) = place_card(screen, card_size, Some(target), &avoid, false);
    let card = Rect::from_min_size(pos, card_size);
    assert!(
        !card.intersects(target) && !card.intersects(avoid[0]),
        "card {card:?} should pick the free top-leading corner"
    );
}

fn assert_ribbon_item_resolves(lesson_id: &str, step_id: &str, item_id: &str) {
    assert!(
        crate::ribbon::spec::find_item(item_id).is_some(),
        "{lesson_id}.{step_id}: unknown ribbon item '{item_id}'"
    );
    assert!(
        super::tab_of_item(item_id).is_some(),
        "{lesson_id}.{step_id}: ribbon item '{item_id}' has no owning tab"
    );
    assert!(
        super::group_of_item(item_id).is_some(),
        "{lesson_id}.{step_id}: ribbon item '{item_id}' has no owning group"
    );
}

fn assert_target_valid(lesson_id: &str, step_id: &str, target: super::Target) {
    match target {
        super::Target::RibbonTab(tab_id) => {
            assert!(
                crate::ribbon::spec::tab(tab_id).is_some(),
                "{lesson_id}.{step_id}: unknown ribbon tab '{tab_id}'"
            );
        }
        super::Target::RibbonButton(item_id) => {
            assert_ribbon_item_resolves(lesson_id, step_id, item_id);
        }
        super::Target::RibbonButtonAny(item_ids) => {
            assert!(
                !item_ids.is_empty(),
                "{lesson_id}.{step_id}: empty RibbonButtonAny"
            );
            for &item_id in item_ids {
                assert_ribbon_item_resolves(lesson_id, step_id, item_id);
            }
        }
        super::Target::TopBarButton(id) => {
            let known = match id {
                "strip.preview" => crate::ribbon::spec::STRIP
                    .items
                    .iter()
                    .any(|i| i.id == crate::ribbon::spec::STRIP_PREVIEW.id),
                "strip.publish" => crate::ribbon::spec::STRIP
                    .items
                    .iter()
                    .any(|i| i.id == crate::ribbon::spec::STRIP_PUBLISH.id),
                "ribbon.more_tabs" | "quick_access.save" => true,
                _ => false,
            };
            assert!(
                known,
                "{lesson_id}.{step_id}: unknown top bar button '{id}'"
            );
        }
        super::Target::StatusButton(id) => {
            assert_eq!(
                id, "status.check_course",
                "{lesson_id}.{step_id}: unexpected status button '{id}'"
            );
        }
        super::Target::Panel(panel) => {
            assert!(
                crate::dock::Panel::ALL.contains(&panel),
                "{lesson_id}.{step_id}: unknown panel {panel:?}"
            );
        }
        super::Target::Dialog(_)
        | super::Target::Canvas
        | super::Target::CanvasObject(_)
        | super::Target::SlideInList(_) => {}
    }
}

fn assert_lesson_practice_course_valid(lesson: &super::Lesson) {
    let course = super::practice_course(lesson);
    for slide in course.slides() {
        assert!(
            slide.objects.is_empty()
                || course
                    .slide_placeholders(slide)
                    .iter()
                    .all(|place| slide.place_claimants(&place.id).next().is_some()),
            "{}: an empty place is left on {}",
            lesson.id,
            slide.id
        );
    }
    let issues = course.validate();
    let errors: Vec<_> = issues
        .iter()
        .filter(|i| i.severity == coursecraft_course::Severity::Error)
        .collect();
    assert!(
        errors.is_empty(),
        "practice course for {} must have 0 errors, got {errors:?}",
        lesson.id
    );
    if lesson.id == "publish-course" {
        let warnings: Vec<_> = issues
            .iter()
            .filter(|i| i.severity == coursecraft_course::Severity::Warning)
            .collect();
        assert_eq!(
            warnings.len(),
            1,
            "publish-course practice course must start with exactly 1 warning, got {warnings:?}"
        );
        let fix = coursecraft_course::logic_guard::suggest_logic_fix(
            &course,
            &warnings[0].path,
            &warnings[0].message,
        );
        assert!(
            matches!(
                fix,
                Some(coursecraft_course::logic_guard::LogicFix::AllowBaseClicks { .. })
            ),
            "expected AllowBaseClicks fix, got {fix:?}"
        );
    }
}

fn assert_step_target_declared(lesson: &super::Lesson, step_idx: usize, editor: &crate::Editor) {
    let step = &lesson.steps[step_idx];
    assert!(
        step.spec_targets.contains(&(step.target)(editor)),
        "{}.{} returned target not listed in spec_targets",
        lesson.id,
        step.id
    );
}

#[test]
fn every_lesson_metadata_and_targets_resolve_in_ribbon_spec() {
    use std::collections::BTreeSet;

    let mut lesson_ids = BTreeSet::new();
    for lesson in LESSONS {
        assert!(
            lesson_ids.insert(lesson.id),
            "duplicate lesson id: {}",
            lesson.id
        );
        assert!(
            (3..=5).contains(&lesson.minutes),
            "lesson {} minutes {} should be 3..=5",
            lesson.id,
            lesson.minutes
        );
        assert!(
            (5..=9).contains(&lesson.steps.len()),
            "lesson {} has {} steps, expected 5..=9",
            lesson.id,
            lesson.steps.len()
        );
        assert_lesson_practice_course_valid(lesson);

        let mut step_ids = BTreeSet::new();
        for step in lesson.steps {
            assert!(
                step_ids.insert(step.id),
                "duplicate step id {} in {}",
                step.id,
                lesson.id
            );
            let text = (step.text)();
            assert!(
                !text.trim().is_empty(),
                "empty text in {}.{}",
                lesson.id,
                step.id
            );
            let lower = text.to_ascii_lowercase();
            for bad in [
                "top right",
                "top left",
                "bottom right",
                "bottom left",
                "on the left",
                "on the right",
            ] {
                assert!(
                    !lower.contains(bad),
                    "{}.{} should be RTL-safe (avoid '{bad}'): {text}",
                    lesson.id,
                    step.id
                );
            }
            assert!(
                !step.spec_targets.is_empty(),
                "{}.{} must declare spec_targets",
                lesson.id,
                step.id
            );
            for &target in step.spec_targets {
                assert_target_valid(lesson.id, step.id, target);
            }
        }
    }

    // Contextual tab lookup must find Button Tools › Format › On Click.
    assert_eq!(
        super::tab_of_item("button_fmt.action"),
        Some("button_format")
    );
    assert_eq!(
        super::group_of_item("button_fmt.action"),
        Some("button_action")
    );
}

#[test]
fn publish_and_trigger_targets_resolve_in_live_frame() {
    let mut h = ribbon_harness((1400.0, 900.0));
    assert!(h.editor.start_tutorial("publish-course"));
    h.idle_frame();
    let rects = super::read_rects(&h.ctx);
    assert!(
        super::resolve_target(
            &h.editor,
            &h.ctx,
            super::Target::StatusButton("status.check_course"),
            &rects
        )
        .is_some(),
        "status.check_course must resolve in a live frame"
    );
    assert!(
        super::resolve_target(
            &h.editor,
            &h.ctx,
            super::Target::TopBarButton("strip.publish"),
            &rects
        )
        .is_some(),
        "strip.publish must resolve in a live frame"
    );

    h.editor.ui.show_validation_window = true;
    h.idle_frame();
    let rects = super::read_rects(&h.ctx);
    assert!(
        super::resolve_target(
            &h.editor,
            &h.ctx,
            super::Target::Dialog("Check course"),
            &rects
        )
        .is_some(),
        "Dialog(\"Check course\") must resolve while open"
    );
    h.editor.ui.show_validation_window = false;

    h.editor.open_publish_dialog();
    h.idle_frame();
    let rects = super::read_rects(&h.ctx);
    assert!(
        super::resolve_target(
            &h.editor,
            &h.ctx,
            super::Target::Dialog("Publish course"),
            &rects
        )
        .is_some(),
        "Dialog(\"Publish course\") must resolve while open"
    );
    h.editor.ui.publish.open = false;

    crate::toolbar::insert_trigger(&mut h.editor);
    h.idle_frame();
    let rects = super::read_rects(&h.ctx);
    assert!(
        super::resolve_target(
            &h.editor,
            &h.ctx,
            super::Target::Dialog("trigger_editor"),
            &rects
        )
        .is_some(),
        "Dialog(\"trigger_editor\") must resolve while open"
    );
}

fn set_mc_prompt(h: &mut TestHarness, slide: &str, prompt: &str) {
    let mut q = h
        .editor
        .session
        .course
        .slide(slide)
        .and_then(|s| s.question.clone())
        .expect("question on slide");
    q.prompt = prompt.to_owned();
    h.editor
        .run("question.set", json!({ "slide": slide, "question": q }))
        .expect("question.set prompt");
}

fn mark_mc_choice_correct(h: &mut TestHarness, slide: &str, correct_id: &str) {
    let mut q = h
        .editor
        .session
        .course
        .slide(slide)
        .and_then(|s| s.question.clone())
        .expect("question on slide");
    for choice in &mut q.choices {
        choice.correct = choice.id == correct_id;
    }
    h.editor
        .run("question.set", json!({ "slide": slide, "question": q }))
        .expect("question.set correct choice");
}

#[test]
fn first_quiz_full_playthrough() {
    let mut h = ribbon_harness((1400.0, 900.0));
    assert!(h.editor.start_tutorial("first-quiz"));
    h.idle_frame();

    let lesson = find_lesson("first-quiz").expect("first-quiz");
    assert_eq!(active_step_id(&h), Some("add-question"));
    assert!(h.find_text("Step 1 of 6").is_some());
    assert_step_target_declared(lesson, 0, &h.editor);

    // Step 1: add a multiple choice question via the real toolbar helper (same as Slides > Question).
    h.editor.ui.ribbon.tab = "slides";
    h.idle_frame();
    assert!(
        h.editor
            .ui
            .tutorials
            .active
            .as_ref()
            .and_then(|a| a.last_target_rect)
            .is_some()
    );
    crate::toolbar::insert_question(
        &mut h.editor,
        coursecraft_course::QuestionKind::MultipleChoice,
    );
    h.idle_frame();
    let q_slide = current_slide_id(&h);
    assert_eq!(h.editor.session.course.slides().count(), 2);
    assert_eq!(active_step_id(&h), Some("write-question"));
    assert!(h.find_text("Step 2 of 6").is_some());
    assert_step_target_declared(lesson, 1, &h.editor);

    // Step 2: write the question prompt.
    set_mc_prompt(&mut h, &q_slide, "What color is the sky?");
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("mark-correct"));
    assert!(h.find_text("Step 3 of 6").is_some());
    assert_step_target_declared(lesson, 2, &h.editor);

    // Step 3: mark another choice (choice "b") as the right answer.
    mark_mc_choice_correct(&mut h, &q_slide, "b");
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("look-at-feedback"));
    assert!(h.find_text("Step 4 of 6").is_some());
    assert_step_target_declared(lesson, 3, &h.editor);

    // Step 4: select the Correct feedback layer to look at feedback.
    let correct_layer = h
        .editor
        .session
        .course
        .slide(&q_slide)
        .and_then(|s| s.question.as_ref())
        .and_then(|q| q.correct_layer.clone())
        .expect("correct feedback layer");
    h.editor.selection.layer = Some(correct_layer);
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("add-results-slide"));
    assert!(h.find_text("Step 5 of 6").is_some());

    // Step 5: add a results slide (this changes selection to the results slide and clears layer!).
    // Viewed feedback layer must stay remembered so we advance cleanly to Preview.
    crate::toolbar::insert_results_slide(&mut h.editor);
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("preview-quiz"));
    assert!(h.find_text("Step 6 of 6").is_some());

    // Step 6: open Preview whole course -> marks lesson complete!
    h.editor.open_preview_at(None);
    h.idle_frame();
    assert!(h.editor.tutorials_done().contains(&"first-quiz".to_owned()));
    assert_eq!(active_step_id(&h), Some("complete"));

    // Close Preview -> completion card -> Done leaves practice course open.
    h.editor.preview = None;
    h.idle_frame();
    assert!(h.find_text("Lesson complete").is_some());
    assert!(click_text(&mut h, "Done"));
    h.idle_frame();
    assert!(h.editor.ui.tutorials.active.is_none());
    assert!(h.editor.session.course.results_slides().next().is_some());
}

#[test]
fn first_quiz_wrong_order_and_deletion() {
    let mut h = ribbon_harness((1400.0, 900.0));
    assert!(h.editor.start_tutorial("first-quiz"));
    h.idle_frame();

    // Wrong order: add the question, then add the results slide BEFORE writing the
    // prompt, marking the right answer, or viewing feedback.
    crate::toolbar::insert_question(
        &mut h.editor,
        coursecraft_course::QuestionKind::MultipleChoice,
    );
    let q_slide = current_slide_id(&h);
    h.idle_frame();
    crate::toolbar::insert_results_slide(&mut h.editor);
    let results_slide = current_slide_id(&h);
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("write-question"));

    // Now write prompt, mark answer, and view feedback -> skips step 5 straight to Preview!
    set_mc_prompt(&mut h, &q_slide, "Is water wet?");
    mark_mc_choice_correct(&mut h, &q_slide, "b");
    let incorrect_layer = h
        .editor
        .session
        .course
        .slide(&q_slide)
        .and_then(|s| s.question.as_ref())
        .and_then(|q| q.incorrect_layer.clone())
        .expect("incorrect layer");
    h.editor.selection.slide = q_slide.clone();
    h.editor.selection.layer = Some(incorrect_layer);
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("preview-quiz"));

    // Delete the results slide -> returns to add-results-slide!
    h.editor
        .run("slide.delete", json!({ "slide": results_slide }))
        .expect("delete results slide");
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("add-results-slide"));

    // Undo restores results slide -> back to preview-quiz.
    let _ = h.editor.session.undo();
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("preview-quiz"));

    // Delete the question slide -> returns to add-question!
    h.editor
        .run("slide.delete", json!({ "slide": q_slide }))
        .expect("delete question slide");
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("add-question"));

    // Undo restores the question slide with its marked answer -> back to preview-quiz!
    let _ = h.editor.session.undo();
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("preview-quiz"));
}

fn add_button(h: &mut TestHarness, label: &str) -> String {
    let slide = current_slide_id(h);
    let res = h
        .editor
        .run(
            "object.add",
            json!({
                "slide": slide,
                "kind": { "type": "button", "label": label },
                "frame": { "x": 200.0, "y": 380.0, "w": 200.0, "h": 54.0 }
            }),
        )
        .expect("object.add button");
    res["id"].as_str().expect("button id").to_owned()
}

fn add_layer(h: &mut TestHarness, name: &str) -> String {
    let slide = current_slide_id(h);
    let res = h
        .editor
        .run("layer.add", json!({ "slide": slide, "name": name }))
        .expect("layer.add");
    res["id"].as_str().expect("layer id").to_owned()
}

#[test]
fn button_opens_layer_full_playthrough() {
    let mut h = ribbon_harness((1400.0, 900.0));
    assert!(h.editor.start_tutorial("button-opens-layer"));
    h.idle_frame();

    let lesson = find_lesson("button-opens-layer").expect("button-opens-layer");
    assert_eq!(active_step_id(&h), Some("add-button"));
    assert!(h.find_text("Step 1 of 5").is_some());

    // Step 1: add a button.
    let btn_id = add_button(&mut h, "Open note");
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("add-layer"));
    assert!(h.find_text("Step 2 of 5").is_some());

    // Step 2: add a layer.
    let layer_id = add_layer(&mut h, "Note");
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("write-on-layer"));
    assert!(h.find_text("Step 3 of 5").is_some());

    // Step 3: select the layer and add text on it.
    let slide = current_slide_id(&h);
    h.editor.selection.layer = Some(layer_id.clone());
    h.idle_frame();
    assert!(
        lesson.steps[2]
            .spec_targets
            .contains(&(lesson.steps[2].target)(&h.editor))
    );
    let layer_text = h
        .editor
        .run(
            "object.add",
            json!({
                "slide": slide,
                "layer": layer_id,
                "kind": { "type": "text", "text": "Hello from the layer!" },
                "frame": { "x": 180.0, "y": 220.0, "w": 420.0, "h": 72.0 }
            }),
        )
        .expect("object.add layer text");
    assert!(layer_text["id"].as_str().is_some());
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("add-trigger"));
    assert!(h.find_text("Step 4 of 5").is_some());

    // Step 4: return to Base layer, select button (target becomes Button Tools > Format > On Click).
    h.editor.selection.layer = None;
    h.editor.selection.object = Some(btn_id.clone());
    h.idle_frame();
    assert_eq!(
        (lesson.steps[3].target)(&h.editor),
        super::Target::RibbonButton("button_fmt.action")
    );
    assert!(
        lesson.steps[3]
            .spec_targets
            .contains(&(lesson.steps[3].target)(&h.editor))
    );

    // Add the "Show layer when clicked" trigger.
    h.editor
        .run(
            "trigger.add",
            json!({
                "slide": slide,
                "trigger": {
                    "when": { "event": "click", "object": btn_id },
                    "action": { "action": "show_layer", "layer": layer_id }
                }
            }),
        )
        .expect("trigger.add show_layer");
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("preview-button"));
    assert!(h.find_text("Step 5 of 5").is_some());

    // Step 5: open Preview, then click the button to open the layer -> complete!
    h.editor.open_preview();
    h.idle_frame();
    assert!(
        !h.editor
            .tutorials_done()
            .contains(&"button-opens-layer".to_owned()),
        "lesson must wait until the button opens the layer in Preview"
    );
    let btn_pos = h
        .find_text("Open note")
        .expect("Open note button in Preview");
    h.click_at(btn_pos);
    h.idle_frame();
    assert!(
        h.editor
            .tutorials_done()
            .contains(&"button-opens-layer".to_owned())
    );
    assert_eq!(active_step_id(&h), Some("complete"));

    h.editor.preview = None;
    h.idle_frame();
    assert!(h.find_text("Lesson complete").is_some());
}

#[test]
fn button_opens_layer_wrong_order_and_deletion() {
    let mut h = ribbon_harness((1400.0, 900.0));
    assert!(h.editor.start_tutorial("button-opens-layer"));
    h.idle_frame();

    // Wrong order: add layer and write on it BEFORE adding the button.
    let slide = current_slide_id(&h);
    let layer_id = add_layer(&mut h, "Info");
    let text_res = h
        .editor
        .run(
            "object.add",
            json!({
                "slide": slide,
                "layer": layer_id,
                "kind": { "type": "text", "text": "Details here." },
                "frame": { "x": 180.0, "y": 220.0, "w": 360.0, "h": 64.0 }
            }),
        )
        .expect("add text on layer");
    let layer_text_id = text_res["id"].as_str().expect("layer text id").to_owned();
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("add-button"));

    // Now add button -> skips steps 2 and 3 straight to add-trigger!
    let btn_id = add_button(&mut h, "Show info");
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("add-trigger"));

    // Add trigger -> advances to preview-button.
    h.editor
        .run(
            "trigger.add",
            json!({
                "slide": slide,
                "trigger": {
                    "when": { "event": "click", "object": btn_id },
                    "action": { "action": "show_layer", "layer": layer_id }
                }
            }),
        )
        .expect("add trigger");
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("preview-button"));

    // Delete the text on the layer -> returns to write-on-layer!
    h.editor
        .run(
            "object.delete",
            json!({ "slide": slide, "layer": layer_id, "object": layer_text_id }),
        )
        .expect("delete layer text");
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("write-on-layer"));

    // Undo restores layer text -> back to preview-button.
    let _ = h.editor.session.undo();
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("preview-button"));

    // Delete the layer -> returns to add-layer!
    h.editor
        .run("layer.delete", json!({ "slide": slide, "layer": layer_id }))
        .expect("delete layer");
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("add-layer"));

    // Delete the button -> returns to add-button!
    h.editor
        .run("object.delete", json!({ "slide": slide, "object": btn_id }))
        .expect("delete button");
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("add-button"));
}

fn click_button_labeled(h: &mut TestHarness, label: &str) {
    let pos = h
        .last_widgets
        .iter()
        .find(|w| w.role == egui::accesskit::Role::Button && w.label.as_deref() == Some(label))
        .unwrap_or_else(|| panic!("Button '{label}' not found"))
        .bounds
        .center();
    h.click_at(pos);
}

fn fix_check_course_warning(h: &mut TestHarness) {
    assert!(
        click_text(h, "1 thing to check"),
        "status bar check pill should be clickable"
    );
    h.idle_frame();
    assert!(h.editor.ui.show_validation_window);
    assert_eq!(active_step_id(h), Some("fix-issue"));
    assert!(h.find_text("Step 2 of 5").is_some());
    assert!(
        h.find_text("Allow clicks on base slide").is_some(),
        "Check course must offer Allow clicks on base slide fix"
    );
    let active = h.editor.ui.tutorials.active.as_ref().expect("active");
    let card = active.last_card_rect.expect("card rect");
    let dlg = active.last_target_rect.expect("Check course rect");
    assert!(
        !card.intersects(dlg),
        "card {card:?} must not overlap Check course {dlg:?}"
    );
    click_button_labeled(h, "Allow clicks on base slide");
    h.idle_frame();
    assert_eq!(h.editor.ui.validation_warnings, 0);
    assert_eq!(active_step_id(h), Some("close-check-course"));
    assert!(h.find_text("Step 3 of 5").is_some());
    click_button_labeled(h, "Close");
    h.idle_frame();
    assert!(!h.editor.ui.show_validation_window);
}

fn run_publish_course_playthrough(choice: &str, expected_dest: crate::publish::PublishDestination) {
    let mut h = ribbon_harness((1400.0, 900.0));
    assert!(h.editor.start_tutorial("publish-course"));
    h.idle_frame();

    assert_eq!(active_step_id(&h), Some("open-check-course"));
    assert!(h.find_text("Step 1 of 5").is_some());
    assert_eq!(h.editor.ui.validation_errors, 0);
    assert_eq!(h.editor.ui.validation_warnings, 1);

    // Steps 1-3: open Check course, fix the warning, close Check course.
    fix_check_course_warning(&mut h);
    assert_eq!(active_step_id(&h), Some("open-publish"));
    assert!(h.find_text("Step 4 of 5").is_some());

    // Step 4: click Publish at the top of the window.
    assert!(click_text(&mut h, "Publish"));
    h.idle_frame();
    assert!(h.editor.ui.publish.open);
    assert_eq!(
        h.editor.ui.publish.destination,
        crate::publish::PublishDestination::Review,
        "practice course must open Publish on For review so Web/LMS is a real choice"
    );
    assert_eq!(active_step_id(&h), Some("choose-destination"));
    assert!(h.find_text("Step 5 of 5").is_some());

    // Step 5: choose Web or LMS on the left -> lesson completes WITHOUT publishing!
    let dest_pos = h.find_text_last(choice).expect("destination choice");
    h.click_at(dest_pos);
    h.idle_frame();
    assert_eq!(h.editor.ui.publish.destination, expected_dest);
    assert!(
        h.editor
            .tutorials_done()
            .contains(&"publish-course".to_owned()),
        "choosing {choice} must mark publish-course complete"
    );
    assert_eq!(active_step_id(&h), Some("complete"));
    // Completion card waits while Publish is open so it never covers the dialog.
    assert!(h.find_text("Lesson complete").is_none());

    // Close Publish -> completion card appears.
    h.editor.ui.publish.open = false;
    h.idle_frame();
    assert!(h.find_text("Lesson complete").is_some());
}

#[test]
fn publish_course_full_playthrough_web_and_lms() {
    use crate::publish::PublishDestination;

    run_publish_course_playthrough("Web", PublishDestination::Web);
    run_publish_course_playthrough("LMS", PublishDestination::Lms);
}

#[test]
fn publish_course_wrong_order_and_deletion() {
    let mut h = ribbon_harness((1400.0, 900.0));
    assert!(h.editor.start_tutorial("publish-course"));
    h.idle_frame();

    let slide = h
        .editor
        .session
        .course
        .slides()
        .next()
        .expect("slide 1")
        .id
        .clone();
    let layer = h
        .editor
        .session
        .course
        .slides()
        .next()
        .expect("slide 1")
        .layers[0]
        .id
        .clone();

    // Wrong order: delete the Note layer BEFORE opening Check course.
    h.editor
        .run("layer.delete", json!({ "slide": slide, "layer": layer }))
        .expect("delete Note layer");
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("open-check-course"));

    // Now open Check course -> fix-issue is already satisfied, and closing immediately leads to Publish!
    h.editor.ui.show_validation_window = true;
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("close-check-course"));

    // Undo restores the Note layer warning -> goes right back to fix-issue!
    let _ = h.editor.session.undo();
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("fix-issue"));
}

#[test]
fn start_page_and_help_picker_show_all_four_lessons() {
    assert_eq!(LESSONS.len(), 4);
    let mut h = ribbon_harness((1280.0, 960.0));
    h.editor.ui.show_welcome = true;
    h.editor.ui.has_loaded_course = false;
    h.idle_frame();

    for lesson in LESSONS {
        assert!(
            h.last_widgets.iter().any(|w| {
                w.role == egui::accesskit::Role::Button
                    && w.label.as_deref().is_some_and(|l| l.contains(lesson.title))
            }),
            "Start page must list lesson '{}'",
            lesson.title
        );
    }

    h.editor.ui.show_welcome = false;
    h.editor.ui.has_loaded_course = true;
    h.idle_frame();
    h.editor.open_tutorials_picker();
    h.idle_frame();
    h.idle_frame();
    for lesson in LESSONS {
        assert!(
            h.last_widgets.iter().any(|w| {
                w.role == egui::accesskit::Role::Button
                    && w.label.as_deref().is_some_and(|l| l.contains(lesson.title))
            }),
            "Tutorials picker must list lesson '{}' (buttons: {:?})",
            lesson.title,
            h.last_widgets
                .iter()
                .filter(|w| w.role == egui::accesskit::Role::Button)
                .filter_map(|w| w.label.as_deref())
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn first_quiz_preview_step_directs_user_to_whole_course_preview() {
    let lesson = find_lesson("first-quiz").expect("first-quiz");
    let step6 = &lesson.steps[5];
    assert_eq!(step6.id, "preview-quiz");
    let text = (step6.text)();
    assert!(
        text.contains("Preview whole course"),
        "Step 5 selects the Results Slide, so step 6 must tell the user to choose 'Preview whole course' (not single-slide Preview): {text}"
    );
}

#[test]
fn button_opens_layer_step_4_returns_to_base_layer_when_layer_button_selected() {
    let mut h = ribbon_harness((1400.0, 900.0));
    assert!(h.editor.start_tutorial("button-opens-layer"));
    h.idle_frame();

    let _base_btn = add_button(&mut h, "Open note");
    let layer_id = add_layer(&mut h, "Note");
    let slide = current_slide_id(&h);
    let layer_btn = h
        .editor
        .run(
            "object.add",
            json!({
                "slide": slide,
                "layer": layer_id,
                "kind": { "type": "button", "label": "Close" },
                "frame": { "x": 180.0, "y": 220.0, "w": 160.0, "h": 48.0 }
            }),
        )
        .expect("add button on layer")["id"]
        .as_str()
        .expect("layer button id")
        .to_owned();
    h.editor
        .run(
            "object.add",
            json!({
                "slide": slide,
                "layer": layer_id,
                "kind": { "type": "text", "text": "Hello from layer" },
                "frame": { "x": 180.0, "y": 120.0, "w": 360.0, "h": 64.0 }
            }),
        )
        .expect("add message on layer");

    // Still editing the layer with the layer's button selected -> step 4 is active and
    // must point at Slide Layers (to return to Base layer), NOT Button Tools > On Click.
    h.editor.selection.layer = Some(layer_id);
    h.editor.selection.object = Some(layer_btn);
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("add-trigger"));

    let lesson = find_lesson("button-opens-layer").expect("button-opens-layer");
    assert_eq!(
        (lesson.steps[3].target)(&h.editor),
        super::Target::Panel(crate::dock::Panel::Layers),
        "when a button on a layer is selected, step 4 must guide the user back to Slide Layers first"
    );
}

#[test]
fn undocked_question_and_collapsed_layers_targets_resolve_accurately() {
    // 1. Undocked Question panel must resolve to the bottom Question area, not View > More panels.
    let mut h = ribbon_harness((1400.0, 900.0));
    h.editor.ui.dock.enabled = false;
    assert!(h.editor.start_tutorial("first-quiz"));
    h.idle_frame();

    crate::toolbar::insert_question(
        &mut h.editor,
        coursecraft_course::QuestionKind::MultipleChoice,
    );
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("write-question"));
    assert_eq!(h.editor.ui.bottom_tab, crate::BottomTab::Question);
    let target = h
        .editor
        .ui
        .tutorials
        .active
        .as_ref()
        .and_then(|a| a.last_target_rect)
        .expect("write-question target rect in undocked mode");
    assert!(
        target.min.y > 400.0,
        "open undocked Question panel must point at the bottom panel, not the top ribbon: {target:?}"
    );

    // 2. Undocked collapsed bottom panel must NOT resolve Panel::Layers to a stale bottom rect.
    h.editor.ui.dock.collapsed.bottom = true;
    h.editor.ui.ribbon.tab = "view";
    h.idle_frame();
    let rects = super::read_rects(&h.ctx);
    let layers_target = super::resolve_target(
        &h.editor,
        &h.ctx,
        super::Target::Panel(crate::dock::Panel::Layers),
        &rects,
    )
    .expect("collapsed Layers panel should fall back to View ribbon");
    assert!(
        layers_target.max.y < 160.0,
        "collapsed undocked Layers panel must fall back to View ribbon, not stale rect {layers_target:?}"
    );
}

#[test]
fn master_view_does_not_falsely_fulfill_slide_lesson_steps() {
    let mut h = ribbon_harness((1280.0, 800.0));
    assert!(h.editor.start_tutorial("first-slide"));
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("add-title"));

    // Add a slide master carrying a text placeholder, then enter Master View.
    let master_id = h
        .editor
        .run("master.add", json!({ "title": "Base Master" }))
        .expect("master.add")["id"]
        .as_str()
        .expect("master id")
        .to_owned();
    h.editor
        .run(
            "object.add",
            json!({
                "slide": master_id,
                "kind": { "type": "text", "text": "Header" },
                "frame": { "x": 80.0, "y": 40.0, "w": 400.0, "h": 60.0 }
            }),
        )
        .expect("object.add on master");
    h.editor.ui.master_view = true;
    h.editor.selection.slide = master_id;
    h.idle_frame();
    assert_eq!(
        active_step_id(&h),
        Some("add-title"),
        "entering Master View must not falsely fulfill slide steps from master objects"
    );
}

#[test]
fn publish_course_reads_cached_validation_issues_not_per_frame_validate() {
    let mut h = ribbon_harness((1400.0, 900.0));
    assert!(h.editor.start_tutorial("publish-course"));
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("open-check-course"));

    h.editor.ui.show_validation_window = true;
    h.idle_frame();
    assert_eq!(active_step_id(&h), Some("fix-issue"));

    // Clearing the cached validation_issues without mutating the course proves
    // fix-issue reads the cached list rather than re-running course.validate() every frame.
    h.editor.ui.validation_issues.clear();
    let lesson = find_lesson("publish-course").expect("publish-course");
    let active = h.editor.ui.tutorials.active.as_ref().expect("active");
    assert!(
        (lesson.steps[1].done)(&h.editor, active),
        "fix-issue must read cached editor.ui.validation_issues instead of calling course.validate() every frame"
    );
}
