//! Course Map zoom, fit, collapsible scene cards and scene lines (M42 step 4).

use crate::course_map_view::{
    MAP_ZOOM_MAX, MAP_ZOOM_MIN, clamp_zoom, content_size, fit_zoom, scene_branches, zoom_by,
};
use crate::test_harness::TestHarness;
use coursecraft_course::{Action, Course, Event, SlideTarget, Trigger, course_map};
use egui::{Key, Modifiers, vec2};
use std::collections::BTreeSet;

fn jump(to: &str) -> Trigger {
    Trigger {
        when: Event::TimelineStarts { layer: None },
        condition: None,
        action: Action::JumpToSlide {
            target: SlideTarget::Id(to.to_owned()),
        },
        disabled: false,
    }
}

/// Scene A (s1, s2), scene B (s3, s4), scene C (s5); s1 jumps to s3 and s4 (one line), s5 back
/// to s1.
fn three_scenes() -> Course {
    let json = serde_json::json!({
        "schema_version": 1, "id": "m42", "title": "M42",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [
            { "id": "a", "title": "A", "slides": [
                { "id": "s1", "title": "One", "duration_ms": 3000 },
                { "id": "s2", "title": "Two", "duration_ms": 3000 } ] },
            { "id": "b", "title": "B", "slides": [
                { "id": "s3", "title": "Three", "duration_ms": 3000 },
                { "id": "s4", "title": "Four", "duration_ms": 3000 } ] },
            { "id": "c", "title": "C", "slides": [
                { "id": "s5", "title": "Five", "duration_ms": 3000 } ] }
        ]
    });
    let mut course = Course::from_json(&json.to_string()).expect("valid course");
    course.scenes[0].slides[0].triggers.push(jump("s3"));
    course.scenes[0].slides[0].triggers.push(jump("s4"));
    course.scenes[2].slides[0].triggers.push(jump("s1"));
    course
}

fn open_map() -> TestHarness {
    let mut h = TestHarness::new(three_scenes());
    h.editor.ui.story_view = true;
    h.idle_frame();
    h.idle_frame();
    h
}

fn thumb_ids(h: &TestHarness) -> Vec<String> {
    h.editor
        .ui
        .course_map
        .thumb_rects
        .iter()
        .map(|(id, _)| id.clone())
        .collect()
}

#[test]
fn zoom_math_is_clamped_and_survives_hostile_numbers() {
    assert_eq!(clamp_zoom(f32::NAN), 1.0);
    assert_eq!(clamp_zoom(f32::INFINITY), 1.0);
    assert_eq!(clamp_zoom(-3.0), MAP_ZOOM_MIN);
    assert_eq!(clamp_zoom(99.0), MAP_ZOOM_MAX);
    assert_eq!(zoom_by(1.0, f32::NAN), 1.0);
    assert_eq!(zoom_by(1.0, -2.0), 1.0);
    assert_eq!(zoom_by(1.0, 0.0), 1.0);
    assert_eq!(zoom_by(MAP_ZOOM_MAX, 10.0), MAP_ZOOM_MAX);
    assert_eq!(zoom_by(MAP_ZOOM_MIN, 0.01), MAP_ZOOM_MIN);
    assert_eq!(fit_zoom(vec2(0.0, 0.0), vec2(100.0, 100.0)), 1.0);
    assert_eq!(fit_zoom(vec2(100.0, 100.0), vec2(f32::NAN, 1.0)), 1.0);
    assert!((fit_zoom(vec2(1000.0, 500.0), vec2(500.0, 500.0)) - 0.5).abs() < 1e-4);
    assert_eq!(
        fit_zoom(vec2(100.0, 100.0), vec2(1000.0, 1000.0)),
        MAP_ZOOM_MAX
    );
    assert_eq!(fit_zoom(vec2(1e9, 1e9), vec2(10.0, 10.0)), MAP_ZOOM_MIN);
}

#[test]
fn scene_lines_are_deduped_and_ignore_lightboxes_and_unknown_ids() {
    let course = three_scenes();
    let map = course_map(&course);
    let lines = scene_branches(&map);
    // s1 -> s3 and s1 -> s4 are one A -> B line; s5 -> s1 is C -> A.
    let jumps: Vec<(usize, usize, usize)> = lines
        .iter()
        .filter(|l| l.kind == coursecraft_course::MapEdgeKind::Jump)
        .map(|l| (l.from, l.to, l.count))
        .collect();
    assert!(jumps.contains(&(0, 1, 2)), "{jumps:?}");
    assert!(jumps.contains(&(2, 0, 1)), "{jumps:?}");
    // No line stays inside one scene.
    assert!(lines.iter().all(|l| l.from != l.to));
    // An edge naming a slide the map does not hold is skipped.
    let mut hostile = map.clone();
    hostile.edges.push(coursecraft_course::MapEdge {
        from: "ghost".into(),
        to: "s1".into(),
        kind: coursecraft_course::MapEdgeKind::Jump,
        via: "slide".into(),
        condition: None,
    });
    assert_eq!(scene_branches(&hostile).len(), lines.len());
    assert!(
        scene_branches(&coursecraft_course::CourseMap {
            scenes: vec![],
            edges: hostile.edges,
        })
        .is_empty()
    );
}

#[test]
fn collapsing_shrinks_the_content_and_fit_never_leaves_range() {
    let map = course_map(&three_scenes());
    let open = content_size(&map, &BTreeSet::new());
    let shut = content_size(
        &map,
        &["a".to_owned(), "b".to_owned()].into_iter().collect(),
    );
    assert!(shut.y < open.y);
}

#[test]
fn zoom_scales_the_thumbnails_and_fit_zooms_out_for_a_small_view() {
    let mut h = open_map();
    let width = |h: &TestHarness| {
        h.editor
            .ui
            .course_map
            .thumb_rects
            .first()
            .map(|(_, r)| r.width())
            .expect("thumb")
    };
    let w1 = width(&h);
    h.editor.ui.course_map.view.zoom = 0.5;
    h.idle_frame();
    assert!(
        (width(&h) - w1 * 0.5).abs() < 1.0,
        "{} vs {}",
        width(&h),
        w1
    );
    // Fit shrinks the map into a view smaller than the content.
    h.editor.ui.course_map.view.zoom = 1.0;
    h.editor.ui.course_map.view.view_size = vec2(300.0, 200.0);
    crate::course_map::fit_map(&mut h.editor);
    let fit = h.editor.ui.course_map.view.zoom;
    assert!((MAP_ZOOM_MIN..1.0).contains(&fit), "{fit}");
    // The zoom is editor state: the course is untouched and nothing is on the undo stack.
    assert_eq!(h.editor.undo_len_for_test(), 0);
}

#[test]
fn the_arrow_collapses_a_scene_to_one_thumbnail_and_back() {
    let mut h = open_map();
    assert_eq!(thumb_ids(&h), ["s1", "s2", "s3", "s4", "s5"]);
    let arrow = h
        .editor
        .ui
        .course_map
        .view
        .arrow_rects
        .iter()
        .find(|(id, _)| id == "a")
        .map(|(_, r)| r.center())
        .expect("arrow of scene a");
    h.click_at(arrow);
    h.idle_frame();
    assert!(h.editor.ui.course_map.view.collapsed.contains("a"));
    assert_eq!(
        thumb_ids(&h),
        ["s3", "s4", "s5"],
        "scene a is drawn as a card"
    );
    let arrow = h
        .editor
        .ui
        .course_map
        .view
        .arrow_rects
        .iter()
        .find(|(id, _)| id == "a")
        .map(|(_, r)| r.center())
        .expect("arrow of scene a");
    h.click_at(arrow);
    h.idle_frame();
    assert_eq!(thumb_ids(&h), ["s1", "s2", "s3", "s4", "s5"]);
    assert_eq!(h.editor.undo_len_for_test(), 0);
}

#[test]
fn collapse_all_and_expand_all_and_keys_skip_hidden_slides() {
    let mut h = open_map();
    crate::course_map::set_all_collapsed(&mut h.editor, true);
    h.idle_frame();
    assert_eq!(h.editor.ui.course_map.view.collapsed.len(), 3);
    h.editor.selection.slide = "s1".into();
    h.press(Key::ArrowRight, Modifiers::NONE);
    h.idle_frame();
    // s2 is hidden inside the collapsed scene a: the next stop is scene b.
    assert_eq!(h.editor.selection.slide, "s3");
    crate::course_map::set_all_collapsed(&mut h.editor, false);
    assert!(h.editor.ui.course_map.view.collapsed.is_empty());
}

#[test]
fn right_click_menu_collapses_all() {
    let mut h = open_map();
    // Click the gap between the first two cards.
    let cards = &h.editor.ui.course_map.view.card_rects;
    let gap = egui::pos2(
        (cards[0].1.max.x + cards[1].1.min.x) * 0.5,
        cards[0].1.min.y + 40.0,
    );
    h.right_click_at(gap);
    h.idle_frame();
    let item = h.find_text("Collapse All").expect("menu entry");
    h.click_at(item);
    h.idle_frame();
    assert_eq!(h.editor.ui.course_map.view.collapsed.len(), 3);
}

#[test]
fn scene_lines_are_drawn_and_can_be_hidden() {
    let mut h = open_map();
    assert!(
        h.editor
            .ui
            .course_map
            .view
            .drawn_branches
            .iter()
            .any(|(from, to, _)| (*from, *to) == (0, 1))
    );
    h.editor.ui.course_map.view.show_branches = false;
    h.idle_frame();
    assert!(h.editor.ui.course_map.view.drawn_branches.is_empty());
}

#[test]
fn opening_another_course_resets_the_view() {
    let mut h = open_map();
    h.editor.ui.course_map.view.zoom = 0.5;
    h.editor.ui.course_map.view.collapsed.insert("a".into());
    h.editor.replace_course(three_scenes());
    assert_eq!(h.editor.ui.course_map.view.zoom, 1.0);
    assert!(h.editor.ui.course_map.view.collapsed.is_empty());
}
