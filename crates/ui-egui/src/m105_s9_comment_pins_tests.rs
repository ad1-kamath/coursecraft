//! M105 s9: numbered comment pins on the canvas and comment marks on the
//! timeline ruler, both behind View › Show comments.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::comments_panel::{
    CommentsPanelState, canvas_pins, comment_status_color, comments_shown, timed_comments,
};
use crate::dock::Panel;
use crate::panels;
use crate::test_harness::TestHarness;
use coursecraft_course::{Comment, CommentStatus, Course};
use coursecraft_render::SlideTransform;

const HELLO_COURSE: &str = include_str!("../../../examples/hello-course/course.json");

fn comment(id: &str, slide_id: &str, text: &str) -> Comment {
    Comment {
        id: id.to_owned(),
        reply_to: None,
        slide_id: slide_id.to_owned(),
        layer_id: None,
        x: Some(640.0),
        y: Some(160.0),
        time_ms: None,
        reviewer: "Sam".to_owned(),
        date: "2026-12-21T10:00:00Z".to_owned(),
        text: text.to_owned(),
        status: CommentStatus::Open,
        round: 1,
        source_course_id: "hello-course".to_owned(),
        source_course_version: "1".to_owned(),
    }
}

fn course_with(comments: Vec<Comment>) -> Course {
    let mut course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    course.comments = comments;
    // A slide duration past the pinned times, so the timeline does not clamp
    // the playhead a jump just moved.
    if let Some(slide) = course.slide_mut("s-tabs") {
        slide.duration_ms = 8000;
        for layer in &mut slide.layers {
            layer.duration_ms = 8000;
        }
    }
    course
}

fn harness_with(comments: Vec<Comment>) -> TestHarness {
    let mut h = TestHarness::new_with_size(course_with(comments), (1600.0, 1400.0));
    h.editor.ui.ribbon.visible = true;
    for _ in 0..3 {
        h.idle_frame();
    }
    h
}

#[test]
fn m105_s9_comments_shown_defaults_on_only_with_open_comments_and_the_toggle_wins() {
    let open = course_with(vec![comment("a", "s-intro", "open one")]);
    let mut fixed_only = comment("b", "s-intro", "done one");
    fixed_only.status = CommentStatus::Fixed;
    let fixed = course_with(vec![fixed_only]);
    let none = course_with(vec![]);
    let state = CommentsPanelState::default();
    assert!(
        comments_shown(&open, &state),
        "open comments show pins by default"
    );
    assert!(
        !comments_shown(&fixed, &state),
        "no open comments, no pins by default"
    );
    assert!(!comments_shown(&none, &state));
    let off = CommentsPanelState {
        show_comments: Some(false),
        ..CommentsPanelState::default()
    };
    let on = CommentsPanelState {
        show_comments: Some(true),
        ..CommentsPanelState::default()
    };
    assert!(!comments_shown(&open, &off), "the toggle can hide them");
    assert!(
        comments_shown(&fixed, &on),
        "the toggle can show fixed pins"
    );
}

#[test]
fn m105_s9_pin_colour_follows_status() {
    let p = coursecraft_render::palette(&egui::Context::default());
    assert_eq!(comment_status_color(CommentStatus::Open, &p), p.accent);
    assert_eq!(comment_status_color(CommentStatus::Fixed, &p), p.success);
    assert_eq!(comment_status_color(CommentStatus::WontFix, &p), p.warning);
}

#[test]
fn m105_s9_canvas_pins_number_in_course_order_and_stack_overlaps() {
    let course = course_with(vec![
        comment("a", "s-intro", "first pin"),
        comment("b", "s-intro", "second pin"),
        comment("c", "s-tabs", "other slide"),
        comment("d", "s-intro", "no position"),
    ]);
    let mut course = course;
    course.comments[3].x = None;
    course.comments[3].y = None;
    let t = SlideTransform::fit(
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 720.0)),
        course.slide_size,
    )
    .expect("transform");
    let pins = canvas_pins(&course, "s-intro", None, &t);
    assert_eq!(pins.len(), 1);
    assert_eq!(pins[0].members, ["a", "b"]);
    assert_eq!(pins[0].number, 1);
    // The first pin sits at its stored slide spot (640, 160 of 1280x720).
    assert!((pins[0].rect.center().x - 640.0).abs() < 1.0);
    assert!((pins[0].rect.center().y - 160.0).abs() < 1.0);
    // A layer comment pins only while that layer is the one shown.
    let mut layered = comment("e", "s-tabs", "layer pin");
    layered.layer_id = Some("l2".to_owned());
    layered.x = Some(100.0);
    layered.y = Some(100.0);
    let course = course_with(vec![layered]);
    assert!(canvas_pins(&course, "s-tabs", None, &t).is_empty());
    assert_eq!(canvas_pins(&course, "s-tabs", Some("l2"), &t).len(), 1);
    // Timed comments for the ruler follow the same slide and layer rule.
    let mut timed = comment("f", "s-tabs", "timed pin");
    timed.time_ms = Some(1500);
    let course = course_with(vec![timed]);
    assert_eq!(timed_comments(&course, "s-tabs", None).len(), 1);
    assert!(timed_comments(&course, "s-tabs", Some("l2")).is_empty());
    assert!(timed_comments(&course, "s-intro", None).is_empty());
}

#[test]
fn m105_s9_pin_on_the_canvas_selects_its_comment_not_the_object_under_it() {
    // The pin sits at (640, 160): the middle of the title object's frame.
    let pin = comment("a", "s-intro", "check the title wording");
    let mut h = harness_with(vec![pin]);
    h.editor.selection.slide = "s-intro".to_owned();
    h.idle_frame();
    h.idle_frame();
    let rects = &h.editor.ui.comment_pin_rects;
    assert_eq!(rects.len(), 1, "one pin drawn: {rects:?}");
    assert_eq!(rects[0].0, "a");
    let center = rects[0].1.center();
    // The pin is on the slide at the scaled spot, not native pixels.
    let slide_rect = h.editor.ui.last_slide_rect.expect("slide drawn");
    let expect_x = slide_rect.min.x + slide_rect.width() * (640.0 / 1280.0);
    let expect_y = slide_rect.min.y + slide_rect.height() * (160.0 / 720.0);
    assert!(
        (center.x - expect_x).abs() < 2.0,
        "pin x {center:?} vs {expect_x}"
    );
    assert!(
        (center.y - expect_y).abs() < 2.0,
        "pin y {center:?} vs {expect_y}"
    );
    h.click_at(center);
    h.idle_frame();
    h.idle_frame();
    assert_eq!(
        h.editor.ui.comments_panel.highlighted_comment_id.as_deref(),
        Some("a"),
        "the comment is selected in the panel"
    );
    assert!(
        panels::is_shown(&h.editor, Panel::Comments),
        "the Comments panel opens"
    );
    assert_eq!(
        h.editor.selection.object, None,
        "the title under the pin is not selected"
    );
}

#[test]
fn m105_s9_hovering_a_pin_shows_its_text() {
    let pin = comment("a", "s-intro", "hover unique pin wording");
    let mut h = harness_with(vec![pin]);
    h.editor.selection.slide = "s-intro".to_owned();
    h.idle_frame();
    let center = h.editor.ui.comment_pin_rects[0].1.center();
    h.hover_at(center);
    h.advance_time(1.0);
    for _ in 0..6 {
        h.idle_frame();
    }
    assert!(
        h.find_text("hover unique pin wording").is_some(),
        "hover shows the comment text"
    );
}

#[test]
fn m105_s9_view_show_comments_toggles_pins_off_and_on() {
    let pin = comment("a", "s-intro", "toggle me");
    let mut h = harness_with(vec![pin]);
    h.editor.selection.slide = "s-intro".to_owned();
    h.idle_frame();
    assert_eq!(h.editor.ui.comment_pin_rects.len(), 1, "shown by default");
    let view = h.find_text("View").expect("View tab");
    h.click_at(view);
    h.idle_frame();
    h.idle_frame();
    let toggle = h.find_text("Show comments").expect("Show comments toggle");
    h.click_at(toggle);
    h.idle_frame();
    h.idle_frame();
    assert_eq!(
        h.editor.ui.comments_panel.show_comments,
        Some(false),
        "the toggle turned pins off"
    );
    assert!(
        h.editor.ui.comment_pin_rects.is_empty(),
        "no pins drawn while off"
    );
    // The ribbon toggle is pressed again to bring them back.
    let toggle = h.find_text("Show comments").expect("Show comments toggle");
    h.click_at(toggle);
    h.idle_frame();
    h.idle_frame();
    assert_eq!(h.editor.ui.comments_panel.show_comments, Some(true));
    assert_eq!(h.editor.ui.comment_pin_rects.len(), 1, "pins are back");
}

#[test]
fn m105_s9_timeline_mark_at_the_comment_time_selects_it() {
    let mut timed = comment("a", "s-tabs", "timed hazard note");
    timed.x = None;
    timed.y = None;
    timed.time_ms = Some(1500);
    timed.layer_id = Some("l2".to_owned());
    let mut h = harness_with(vec![timed]);
    h.editor.selection.slide = "s-tabs".to_owned();
    h.editor.selection.layer = Some("l2".to_owned());
    h.idle_frame();
    h.idle_frame();
    let marks = &h.editor.ui.timeline.comment_mark_rects;
    assert_eq!(marks.len(), 1, "one timeline mark: {marks:?}");
    assert_eq!(marks[0].0, "a");
    let center = marks[0].1.center();
    h.click_at(center);
    h.idle_frame();
    h.idle_frame();
    assert_eq!(
        h.editor.ui.comments_panel.highlighted_comment_id.as_deref(),
        Some("a"),
        "the mark selects its comment"
    );
    assert!(panels::is_shown(&h.editor, Panel::Comments), "panel opens");
    // Hidden with the toggle, like the canvas pins.
    h.editor.ui.comments_panel.show_comments = Some(false);
    h.idle_frame();
    h.idle_frame();
    assert!(
        h.editor.ui.timeline.comment_mark_rects.is_empty(),
        "no marks while Show comments is off"
    );
    assert!(
        h.editor.ui.comment_pin_rects.is_empty(),
        "no pins while Show comments is off"
    );
}

#[test]
fn m105_s9_layer_pin_shows_only_on_its_layer() {
    let mut layered = comment("a", "s-tabs", "layer two note");
    layered.layer_id = Some("l2".to_owned());
    layered.x = Some(200.0);
    layered.y = Some(200.0);
    let mut h = harness_with(vec![layered]);
    h.editor.selection.slide = "s-tabs".to_owned();
    h.idle_frame();
    h.idle_frame();
    assert!(
        h.editor.ui.comment_pin_rects.is_empty(),
        "the base view shows no layer pin"
    );
    h.editor.selection.layer = Some("l2".to_owned());
    h.idle_frame();
    h.idle_frame();
    assert_eq!(h.editor.ui.comment_pin_rects.len(), 1, "shown on its layer");
}

#[test]
fn deep_thread_keeps_course_order_with_filters() {
    use crate::comments_panel::grouped_comments;
    let n = coursecraft_course::MAX_COMMENTS;
    let course = course_with(
        (0..n)
            .map(|i| {
                let mut c = comment(&i.to_string(), "s-intro", "thread");
                c.reply_to = i.checked_sub(1).map(|parent| parent.to_string());
                if i == 0 {
                    c.status = CommentStatus::Fixed;
                }
                c
            })
            .collect(),
    );
    let mut state = CommentsPanelState::default();
    assert!(
        grouped_comments(&course, &state)[0]
            .rows
            .iter()
            .copied()
            .eq(0..n)
    );
    state.status_filter = Some(CommentStatus::Open);
    assert!(
        grouped_comments(&course, &state)[0]
            .rows
            .iter()
            .copied()
            .eq(1..n)
    );
}

#[test]
fn counted_edge_groups_preserve_all_targets_and_times() {
    let course = course_with(
        (0..1001)
            .map(|i| {
                let mut c = comment(&i.to_string(), "s-tabs", "edge");
                c.x = Some(1279.0);
                c.y = Some(1.0);
                c.time_ms = Some(7999);
                c
            })
            .collect(),
    );
    let t = SlideTransform::fit(
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 720.0)),
        course.slide_size,
    )
    .unwrap();
    let pins = canvas_pins(&course, "s-tabs", None, &t);
    let marks = timed_comments(&course, "s-tabs", None);
    assert_eq!((pins.len(), marks.len()), (1, 1));
    assert!(t.slide_rect().contains_rect(pins[0].rect));
    assert_eq!(marks[0].time_ms, 7999);
    assert_eq!(pins[0].members, marks[0].members);
    assert!(
        pins[0]
            .members
            .iter()
            .eq(course.comments.iter().map(|c| &c.id))
    );
    assert_eq!(
        crate::comments_panel::next_member(&pins[0].members, Some("999")).as_deref(),
        Some("1000")
    );
}

#[test]
fn last_pin_reveals_filtered_row_once() {
    let mut h = harness_with(
        (0..500)
            .map(|i| comment(&i.to_string(), "s-intro", "row"))
            .collect(),
    );
    h.editor.ui.comments_panel.search = "absent".into();
    let last = h.editor.session.course.comments[499].clone();
    h.editor.select_comment(&last);
    assert!(h.editor.ui.comments_panel.search.is_empty());
    assert!(h.editor.ui.comments_panel.reveal_pending);
    h.idle_frame();
    h.idle_frame();
    assert!(!h.editor.ui.comments_panel.reveal_pending);
    let playhead = h.editor.ui.timeline.playhead_ms;
    let row = h.find_text("row").expect("visible row");
    h.scroll_over(row, 300.0);
    h.idle_frame();
    assert_eq!(h.editor.ui.timeline.playhead_ms, playhead);
    assert_eq!(h.editor.selection.slide, "s-intro");
}
