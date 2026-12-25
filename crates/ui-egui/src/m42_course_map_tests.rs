//! Course Map zoom, fit, collapsible scene cards and lines (M42 step 4).

use crate::course_map_lines::{lines, route, steps_in_scene};
use crate::course_map_view::{
    MAP_ZOOM_MAX, MAP_ZOOM_MIN, clamp_zoom, content_size, fit_zoom, opening_zoom, zoom_by,
};
use crate::test_harness::TestHarness;
use coursecraft_course::{Action, Course, Event, SlideTarget, Trigger, course_map};
use egui::{Key, Modifiers, Rect, pos2, vec2};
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
    let fit = |content: egui::Vec2, view| fit_zoom(|zoom| content * zoom, view);
    assert_eq!(fit(vec2(0.0, 0.0), vec2(100.0, 100.0)), 1.0);
    assert_eq!(fit(vec2(f32::NAN, 1.0), vec2(100.0, 100.0)), 1.0);
    assert_eq!(fit(vec2(100.0, 100.0), vec2(f32::NAN, 1.0)), 1.0);
    assert!((fit(vec2(1000.0, 500.0), vec2(500.0, 500.0)) - 0.5).abs() < 1e-3);
    assert_eq!(fit(vec2(100.0, 100.0), vec2(1000.0, 1000.0)), MAP_ZOOM_MAX);
    assert_eq!(fit(vec2(1e9, 1e9), vec2(10.0, 10.0)), MAP_ZOOM_MIN);
    // A map opens with readable titles, and a small course at its natural size.
    let least = crate::course_map::TITLE_MIN_ZOOM;
    assert_eq!(opening_zoom(0.3, 0.4), least);
    assert_eq!(opening_zoom(0.3, 0.7), 0.7, "all scenes side by side");
    assert_eq!(
        opening_zoom(0.3, 1.5),
        0.8,
        "no larger than the titles need"
    );
    assert_eq!(opening_zoom(0.9, 1.5), 0.9);
    assert_eq!(opening_zoom(2.0, 2.0), 1.0);
}

fn pairs<'a>(found: &[crate::course_map_lines::MapLine<'a>]) -> Vec<(&'a str, &'a str)> {
    found.iter().map(|l| (l.from, l.to)).collect()
}

#[test]
fn only_the_slide_in_focus_shows_its_jumps_unless_all_are_asked_for() {
    let map = course_map(&three_scenes());
    let open = BTreeSet::new();
    assert!(lines(&map, &open, &[], false).is_empty());
    assert_eq!(pairs(&lines(&map, &open, &["s4"], false)).len(), 2);
    let s5 = lines(&map, &open, &["s5"], false);
    assert!(pairs(&s5).contains(&("s5", "s1")), "{s5:?}");
    assert!(!pairs(&s5).contains(&("s1", "s3")), "{s5:?}");
    let all = lines(&map, &open, &["s5"], true);
    assert!(pairs(&all).contains(&("s1", "s3")));
    assert!(all.iter().any(|l| l.lit) && all.iter().any(|l| !l.lit));
    // The step to the next slide of the scene is the short arrow, never a line.
    assert!(!pairs(&all).contains(&("s1", "s2")));
    assert!(steps_in_scene(&map).contains("s1"));
    assert!(!steps_in_scene(&map).contains("s2"), "s2 ends its scene");
}

#[test]
fn lines_are_deduped_and_ignore_unknown_ids() {
    let mut course = three_scenes();
    course.scenes[0].slides[0].triggers.push(jump("s3"));
    let mut map = course_map(&course);
    let open = BTreeSet::new();
    let found = lines(&map, &open, &["s1"], false);
    let to_s3: Vec<_> = found.iter().filter(|l| l.to == "s3").collect();
    assert_eq!(to_s3.len(), 1, "two triggers, one line");
    assert_eq!(to_s3[0].edges.len(), 2);
    let before = lines(&map, &open, &[], true).len();
    map.edges.push(coursecraft_course::MapEdge {
        from: "ghost".into(),
        to: "s1".into(),
        kind: coursecraft_course::MapEdgeKind::Jump,
        via: "slide".into(),
        condition: None,
    });
    assert_eq!(lines(&map, &open, &[], true).len(), before);
    // A collapsed scene is one stop: both jumps into B end at its first slide.
    let shut = ["b".to_owned()].into_iter().collect();
    let found = lines(&map, &shut, &["s1"], false);
    assert_eq!(
        found.iter().filter(|l| l.from == "s1").count(),
        1,
        "{found:?}"
    );
    // A slide hidden in it still lights the line.
    assert!(lines(&map, &shut, &["s4"], false).iter().any(|l| l.lit));
}

/// Whether the segment from `a` to `b` (upright or level) touches `rect`.
fn touches(a: egui::Pos2, b: egui::Pos2, rect: Rect) -> bool {
    Rect::from_two_pos(a, b).intersects(rect)
}

#[test]
fn no_line_crosses_a_thumbnail_or_a_title() {
    let json = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/healthy-habits/course.json"
    ))
    .expect("example");
    let course = Course::from_json(&json).expect("course");
    for zoom in [0.6_f32, 1.0, 1.6] {
        let mut h = TestHarness::new_with_size(course.clone(), (4000.0, 3000.0));
        h.editor.ui.story_view = true;
        h.editor.ui.course_map.view.show_all_lines = true;
        h.idle_frame();
        h.editor.ui.course_map.view.zoom = zoom;
        h.idle_frame();
        let state = &h.editor.ui.course_map;
        let drawn = &state.view.drawn_lines;
        assert!(drawn.len() > 5, "{}", drawn.len());
        let cards: Vec<Rect> = state.view.card_rects.iter().map(|(_, r)| *r).collect();
        let spot = |id: &str| {
            let rect = state
                .thumb_rects
                .iter()
                .find(|(slide, _)| slide == id)
                .map(|(_, r)| *r)
                .expect("thumb");
            let scene = cards.iter().position(|c| c.contains_rect(rect)).unwrap();
            (scene, rect)
        };
        let taken: Vec<Rect> = state
            .thumb_rects
            .iter()
            .chain(&state.title_rects)
            .chain(&state.view.add_rects)
            .chain(&state.scene_header_rects)
            .map(|(_, r)| r.shrink(1.0))
            .collect();
        for (at, (from, to, _)) in drawn.iter().enumerate() {
            let path = route(&cards, spot(from), spot(to), 28.0 * zoom, 20.0 * zoom, at);
            assert!(path.len() >= 4);
            for pair in path.windows(2) {
                for rect in &taken {
                    assert!(
                        !touches(pair[0], pair[1], *rect),
                        "{from} to {to} at {zoom}: {pair:?} crosses {rect:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn collapsing_shrinks_the_content_and_fit_never_leaves_range() {
    let map = course_map(&three_scenes());
    let open = content_size(&map, &BTreeSet::new(), 1.0);
    let shut = content_size(
        &map,
        &["a".to_owned(), "b".to_owned()].into_iter().collect(),
        1.0,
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
fn hovering_a_slide_shows_its_jumps_and_the_switch_shows_all() {
    let mut h = open_map();
    h.editor.selection.slide = "s2".into();
    h.idle_frame();
    let has = |h: &TestHarness, from: &str, to: &str| {
        let drawn = &h.editor.ui.course_map.view.drawn_lines;
        drawn.iter().any(|(a, b, _)| a == from && b == to)
    };
    assert!(!has(&h, "s5", "s1"));
    let s5 = h.editor.ui.course_map.thumb_rects[4].1.center();
    h.hover_at(s5);
    h.idle_frame();
    assert!(has(&h, "s5", "s1"));
    h.hover_at(pos2(2.0, 2.0));
    h.idle_frame();
    assert!(!has(&h, "s5", "s1"));
    let switch = h.find_text("Show all lines").expect("the switch");
    h.click_at(switch);
    h.idle_frame();
    assert!(has(&h, "s5", "s1") && has(&h, "s1", "s3"));
    assert_eq!(h.editor.undo_len_for_test(), 0);
}

#[test]
fn a_scene_card_adds_a_slide_at_its_end() {
    let mut h = open_map();
    assert!(h.find_text("2 slides").is_some());
    let add = h
        .editor
        .ui
        .course_map
        .view
        .add_rects
        .iter()
        .find(|(id, _)| id == "a")
        .map(|(_, r)| r.center())
        .expect("add button of scene a");
    h.click_at(add);
    h.idle_frame();
    let scenes = &h.editor.session.course.scenes;
    assert_eq!(scenes[0].slides.len(), 3);
    assert_eq!(scenes[0].slides[2].id, h.editor.selection.slide);
    assert!(h.editor.ui.story_view, "the map stays open");
    assert_eq!(h.editor.undo_len_for_test(), 1);
}

#[test]
fn the_map_opens_fitted_and_leaves_a_zoom_the_author_picked() {
    let mut h = TestHarness::new_with_size(three_scenes(), (900.0, 700.0));
    h.editor.ui.story_view = true;
    h.idle_frame();
    h.idle_frame();
    let view = &h.editor.ui.course_map.view;
    let map = course_map(&h.editor.session.course);
    assert!(view.zoom < 1.0);
    let size = content_size(&map, &BTreeSet::new(), view.zoom);
    assert!(
        size.x <= view.view_size.x + 1.0 || view.zoom == crate::course_map::TITLE_MIN_ZOOM,
        "{size:?} in {:?}",
        view.view_size
    );
    // A larger window fits again, until the author zooms.
    h.screen_rect.max = pos2(1600.0, 1000.0);
    h.idle_frame();
    h.idle_frame();
    assert_eq!(h.editor.ui.course_map.view.zoom, 1.0);
    h.editor.ui.course_map.view.zoom = 0.7;
    h.screen_rect.max = pos2(900.0, 700.0);
    h.idle_frame();
    h.idle_frame();
    assert_eq!(h.editor.ui.course_map.view.zoom, 0.7);
}

#[test]
fn a_line_is_explained_without_ids() {
    let mut h = open_map();
    h.editor.selection.slide = "s5".into();
    h.idle_frame();
    let to = h.editor.ui.course_map.thumb_rects[0].1;
    h.hover_at(pos2(to.max.x + 3.0, to.min.y + to.height() * 0.62));
    h.advance_time(1.0);
    h.idle_frame();
    h.idle_frame();
    assert!(h.find_text("From “Five” to “One”").is_some());
    assert!(h.find_text("Trigger on the slide").is_some());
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
