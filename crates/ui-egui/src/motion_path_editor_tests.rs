//! Editing motion paths: bending segments on the canvas, ready-made shapes, freehand drawing
//! and the path card's options.

use crate::test_harness::TestHarness;
use coursecraft_course::{Course, MotionPath, Point};
use egui::{Event, Key, Modifiers, PointerButton, Pos2, pos2, vec2};
use serde_json::json;

fn hello() -> Course {
    let json = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/hello-course/course.json"
    ))
    .expect("hello course");
    Course::from_json(&json).expect("valid course")
}

/// The intro slide with a small square `mover` selected, in the open area of the slide.
fn harness() -> TestHarness {
    harness_with(|_| {})
}

/// [`harness`] with the slide changed by `change` before it opens.
fn harness_with(change: impl FnOnce(&mut coursecraft_course::Slide)) -> TestHarness {
    let mut course = hello();
    let slide = course.slide_mut("s-intro").expect("s-intro");
    slide.objects.retain(|o| o.id == "title");
    slide.triggers.clear();
    let mut mover = slide.objects[0].clone();
    mover.id = "mover".into();
    mover.name = "Mover".into();
    mover.frame = coursecraft_course::Rect {
        x: 200.0,
        y: 300.0,
        w: 60.0,
        h: 60.0,
    };
    mover.motion_paths.clear();
    slide.objects.push(mover);
    change(slide);
    let mut h = TestHarness::new(course);
    h.editor.ui.snap_to_guides = false;
    h.editor.selection.slide = "s-intro".into();
    h.editor.selection.set_many(["mover"]);
    h.idle_frame();
    h.idle_frame();
    h
}

fn paths(h: &TestHarness) -> Vec<MotionPath> {
    h.editor
        .session
        .course
        .slide("s-intro")
        .and_then(|s| s.object("mover"))
        .map(|(o, _)| o.motion_paths.clone())
        .expect("mover")
}

fn add(h: &mut TestHarness, params: serde_json::Value) {
    let mut all = json!({ "slide": "s-intro", "object": "mover" });
    for (key, value) in params.as_object().expect("object") {
        all[key] = value.clone();
    }
    h.editor.run("object.add_motion_path", all);
    h.idle_frame();
}

/// Screen position of a slide point.
fn at(h: &TestHarness, x: f32, y: f32) -> Pos2 {
    let rect = h.editor.ui.last_slide_rect.expect("slide rect");
    let scale = rect.width() / h.editor.session.course.slide_size.w as f32;
    rect.min + vec2(x * scale, y * scale)
}

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

/// Press, move through `points` and release at the last one.
fn stroke(h: &mut TestHarness, points: &[Pos2]) {
    let (first, last) = (points[0], points[points.len() - 1]);
    h.frame(vec![Event::PointerMoved(first)]);
    h.frame(vec![button(first, true)]);
    for p in points {
        h.frame(vec![Event::PointerMoved(*p)]);
    }
    h.frame(vec![button(last, false)]);
    h.idle_frame();
}

fn straight(h: &mut TestHarness) {
    add(
        h,
        json!({ "points": [{ "x": 0, "y": 0 }, { "x": 400, "y": 0 }] }),
    );
}

#[test]
fn dragging_the_middle_of_a_segment_bends_it_in_one_step() {
    let mut h = harness();
    straight(&mut h);
    let undo = h.editor.session.undo_len();
    let (from, to) = (at(&h, 400.0, 300.0), at(&h, 400.0, 200.0));
    stroke(&mut h, &[from, to]);
    let path = paths(&h).remove(0);
    assert_eq!(h.editor.session.undo_len(), undo + 1);
    assert_eq!(path.points.len(), 2, "the anchors stay");
    let top = path.segment_point(0, 0.5).expect("middle");
    assert!(
        (top.x - 200.0).abs() <= 2.0 && (top.y + 100.0).abs() <= 2.0,
        "{top:?}"
    );
}

#[test]
fn a_curved_segment_has_controls_to_drag() {
    let mut h = harness();
    add(
        &mut h,
        json!({
            "points": [{ "x": 0, "y": 0 }, { "x": 400, "y": 0 }],
            "controls": [[{ "x": 100, "y": -120 }, { "x": 300, "y": -120 }]],
        }),
    );
    let (from, to) = (at(&h, 300.0, 180.0), at(&h, 340.0, 240.0));
    stroke(&mut h, &[from, to]);
    let [c0, c1] = paths(&h)[0].controls[0].expect("curved");
    assert_eq!(c0, Point { x: 140.0, y: -60.0 });
    assert_eq!(
        c1,
        Point {
            x: 300.0,
            y: -120.0
        }
    );
}

#[test]
fn a_press_without_a_move_on_a_bend_handle_changes_nothing() {
    let mut h = harness();
    straight(&mut h);
    let before = (h.editor.session.undo_len(), h.editor.session.revision);
    let p = at(&h, 400.0, 300.0);
    stroke(&mut h, &[p]);
    assert_eq!(
        (h.editor.session.undo_len(), h.editor.session.revision),
        before
    );
    assert_eq!(h.editor.selection.object.as_deref(), Some("mover"));
}

#[test]
fn bend_handles_keep_clear_of_the_frame_and_of_tiny_segments() {
    use crate::canvas::motion_handles::{handles, path_origin};
    use coursecraft_course::BendHandle;
    use coursecraft_render::SlideTransform;

    let mut h = harness();
    // The path runs along the object's top edge, its middle on the top resize handle.
    add(
        &mut h,
        json!({ "points": [{ "x": 0, "y": 0 }, { "x": 200, "y": 0 }] }),
    );
    add(
        &mut h,
        json!({ "points": [{ "x": 0, "y": 0 }, { "x": 2, "y": 0 }, { "x": 2, "y": 0 }] }),
    );
    let slide = h.editor.session.course.slide("s-intro").expect("slide");
    let mut obj = slide.object("mover").expect("mover").0.clone();
    obj.frame.w = 200.0;
    let obj = &obj;
    let size = h.editor.session.course.slide_size;
    let t = SlideTransform::fit(
        egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(size.w as f32, size.h as f32)),
        size,
    )
    .expect("transform");
    let found = handles(obj, &obj.motion_paths[0], path_origin(obj, 0), &t);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].handle, BendHandle::On { t: 0.35 });
    assert!(handles(obj, &obj.motion_paths[1], path_origin(obj, 1), &t).is_empty());
}

#[test]
fn a_click_on_a_path_point_keeps_the_selection() {
    let mut h = harness();
    straight(&mut h);
    let undo = h.editor.session.undo_len();
    let end = at(&h, 600.0, 300.0);
    stroke(&mut h, &[end]);
    assert_eq!(h.editor.selection.object.as_deref(), Some("mover"));
    assert_eq!(h.editor.session.undo_len(), undo);
}

#[test]
fn escape_during_a_bend_leaves_the_path_as_it_was() {
    let mut h = harness();
    straight(&mut h);
    let (before, undo) = (paths(&h), h.editor.session.undo_len());
    let (from, to) = (at(&h, 400.0, 300.0), at(&h, 400.0, 200.0));
    h.frame(vec![Event::PointerMoved(from)]);
    h.frame(vec![button(from, true)]);
    h.frame(vec![Event::PointerMoved(to)]);
    assert!(h.editor.ui.canvas_drag.is_some(), "bending");
    h.press(Key::Escape, Modifiers::NONE);
    assert!(h.editor.ui.canvas_drag.is_none());
    h.frame(vec![button(to, false)]);
    h.idle_frame();
    assert_eq!(paths(&h), before);
    assert_eq!(h.editor.session.undo_len(), undo);
}

/// The middle of a straight path of the selected `mover` is dragged 100 px up.
fn bend_up(h: &mut TestHarness) {
    straight(h);
    let (from, to) = (at(h, 400.0, 300.0), at(h, 400.0, 200.0));
    stroke(h, &[from, to]);
    let path = paths(h).remove(0);
    let top = path.segment_point(0, 0.5).expect("middle");
    assert!(
        (top.x - 200.0).abs() <= 2.0 && (top.y + 100.0).abs() <= 2.0,
        "{top:?}"
    );
}

/// A path lies on the slide as it is written, whichever way its object is turned.
#[test]
fn a_rotated_objects_path_bends_under_the_pointer() {
    let mut h = harness_with(|slide| {
        if let Some(mover) = slide.objects.last_mut() {
            mover.rotation = 45.0;
        }
    });
    bend_up(&mut h);
}

#[test]
fn a_group_members_path_bends_under_the_pointer() {
    let mut h = harness_with(|slide| {
        for object in &mut slide.objects {
            object.group = Some("pair".into());
        }
        slide
            .groups
            .push(serde_json::from_value(json!({ "id": "pair" })).expect("group"));
    });
    h.editor.ui.group_focus = Some("mover".into());
    h.editor.selection.set_many(["mover"]);
    h.idle_frame();
    bend_up(&mut h);
    let slide = h.editor.session.course.slide("s-intro").expect("slide");
    let title = slide.object("title").expect("title").0;
    assert!(title.motion_paths.is_empty(), "only the member's own path");
}

// ---------------------------------------------------------------- shapes and Draw Path

#[test]
fn draw_path_needs_one_object() {
    use crate::ribbon::motion_presets::draw_available;
    let mut h = harness();
    assert_eq!(draw_available(&h.editor), Ok(()));
    h.editor.selection.set_many(["mover", "title"]);
    assert_eq!(draw_available(&h.editor), Err("Select one object"));
    h.editor.selection.clear_objects();
    assert_eq!(draw_available(&h.editor), Err("Select one object"));
}

#[test]
fn escape_during_a_drawing_adds_no_path() {
    let mut h = harness();
    crate::toolbar::insert_draw(&mut h.editor, crate::DrawTool::MotionPath);
    let undo = h.editor.session.undo_len();
    let line = [
        at(&h, 300.0, 400.0),
        at(&h, 400.0, 450.0),
        at(&h, 500.0, 400.0),
    ];
    h.frame(vec![Event::PointerMoved(line[0])]);
    h.frame(vec![button(line[0], true)]);
    for p in line {
        h.frame(vec![Event::PointerMoved(p)]);
    }
    assert!(h.editor.ui.draw.is_some(), "drawing");
    h.press(Key::Escape, Modifiers::NONE);
    assert!(h.editor.ui.draw.is_none());
    assert_eq!(h.editor.ui.placement_tool, None);
    h.frame(vec![button(line[2], false)]);
    h.idle_frame();
    assert!(paths(&h).is_empty());
    assert_eq!(h.editor.session.undo_len(), undo);
}

#[test]
fn a_shape_from_the_menu_starts_when_the_object_appears() {
    let mut h = harness();
    h.editor.ui.timeline.playhead_ms = 700;
    crate::ribbon::motion_presets::add(&mut h.editor, json!({ "preset": "circle" }));
    let path = paths(&h).remove(0);
    assert_eq!(path.points.len(), 5);
    assert_eq!(path.controls.len(), 4);
    assert_eq!(path.start_ms, Some(0));
}

#[test]
fn drawing_on_the_slide_adds_a_smooth_path_once() {
    use crate::{DrawTool, PlacementTool};
    let mut h = harness();
    crate::toolbar::insert_draw(&mut h.editor, DrawTool::MotionPath);
    let undo = h.editor.session.undo_len();
    let line: Vec<Pos2> = (0..=60)
        .map(|i| {
            let x = i as f32 * 8.0;
            at(&h, 230.0 + x, 330.0 + (x / 80.0).sin() * 90.0)
        })
        .collect();
    stroke(&mut h, &line);
    assert_eq!(h.editor.session.undo_len(), undo + 1);
    let path = paths(&h).remove(0);
    assert!(path.relative);
    assert_eq!(path.points[0], Point { x: 0.0, y: 0.0 });
    assert!(path.points.len() <= 12, "{} points", path.points.len());
    assert!(path.controls.iter().any(Option::is_some));
    let end = path.points.last().expect("end");
    assert!((end.x - 480.0).abs() < 2.0, "{end:?}");
    assert_eq!(h.editor.ui.placement_tool, None, "one path per pick");
    assert_eq!(h.editor.selection.object.as_deref(), Some("mover"));
    // A click draws nothing and keeps the tool.
    crate::toolbar::insert_draw(&mut h.editor, DrawTool::MotionPath);
    let p = at(&h, 700.0, 500.0);
    stroke(&mut h, &[p]);
    assert_eq!(paths(&h).len(), 1);
    assert_eq!(
        h.editor.ui.placement_tool,
        Some(PlacementTool::Draw(DrawTool::MotionPath))
    );
}

#[test]
fn a_line_that_ends_near_its_start_closes() {
    use crate::canvas::motion_draw::drawn_shape;
    let ring: Vec<Pos2> = (0..=71)
        .map(|i| {
            let a = (i as f32 * 5.0).to_radians();
            pos2(400.0 + 60.0 * a.cos(), 300.0 + 60.0 * a.sin())
        })
        .collect();
    let shape = drawn_shape(&ring, 1.0).expect("shape");
    assert_eq!(shape.points.first(), shape.points.last());
    // Slips and hostile positions are no path.
    assert_eq!(drawn_shape(&[], 1.0), None);
    assert_eq!(drawn_shape(&[pos2(1.0, 1.0), pos2(3.0, 1.0)], 1.0), None);
    assert_eq!(
        drawn_shape(&[pos2(1.0, 1.0), pos2(f32::NAN, 1.0)], f32::NAN),
        None
    );
}
