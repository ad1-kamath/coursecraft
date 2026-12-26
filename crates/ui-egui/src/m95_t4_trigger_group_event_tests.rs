//! M95 T4: Group triggers by event in the Triggers panel.

use crate::BottomTab;
use crate::test_harness::TestHarness;
use crate::triggers::TriggerGrouping;
use coursecraft_course::{Action, Course, Event as CourseEvent};
use egui::{Event, Modifiers, PointerButton, Pos2, Vec2};

fn course_with_shared_events() -> Course {
    serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m95-t4",
        "title": "M95 T4",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "scene-1",
            "title": "Scene 1",
            "slides": [
                {
                    "id": "s1",
                    "title": "Slide 1",
                    "duration_ms": 5000,
                    "objects": [
                        {
                            "id": "btn1",
                            "name": "Button 1",
                            "kind": {
                                "type": "shape",
                                "shape": "rectangle",
                                "fill": "#2563EB",
                                "text": { "text": "Button 1" }
                            },
                            "frame": { "x": 100.0, "y": 100.0, "w": 160.0, "h": 80.0 }
                        },
                        {
                            "id": "btn2",
                            "name": "Button 2",
                            "kind": {
                                "type": "shape",
                                "shape": "rectangle",
                                "fill": "#2563EB",
                                "text": { "text": "Button 2" }
                            },
                            "frame": { "x": 400.0, "y": 100.0, "w": 160.0, "h": 80.0 }
                        }
                    ],
                    "triggers": [
                        {
                            "when": { "event": "click", "object": "btn1" },
                            "action": { "action": "pause_timeline" }
                        },
                        {
                            "when": { "event": "timeline_starts" },
                            "action": { "action": "change_state", "object": "btn2", "state": "Normal" }
                        },
                        {
                            "when": { "event": "click", "object": "btn1" },
                            "action": { "action": "resume_timeline" }
                        },
                        {
                            "when": { "event": "click", "object": "btn2" },
                            "action": { "action": "change_state", "object": "btn1", "state": "Hidden" }
                        }
                    ]
                },
                {
                    "id": "s2",
                    "title": "Slide 2",
                    "duration_ms": 5000,
                    "objects": []
                }
            ]
        }]
    }))
    .expect("course")
}

fn harness() -> TestHarness {
    let mut h = TestHarness::new_with_size(course_with_shared_events(), (1280.0, 720.0));
    h.editor.selection.slide = "s1".into();
    h.editor.selection.layer = None;
    h.editor.selection.object = None;
    h.editor.ui.bottom_tab = BottomTab::Triggers;
    // A row takes two lines or more: the list needs more than the default height.
    h.editor.ui.timeline.panel_height = 420.0;
    h.idle_frame();
    h.idle_frame();
    h
}

/// Pick `to` in the grouping menu, which shows `from`.
fn choose_grouping(h: &mut TestHarness, from: &str, to: &str) {
    let menu = h.find_text(from).expect("grouping menu");
    h.click_at(menu);
    h.idle_frame();
    let item = h.find_text_last(to).expect("grouping choice");
    h.click_at(item);
    h.idle_frame();
    h.idle_frame();
}

#[test]
fn m95_t4_group_by_event_puts_shared_events_under_one_header() {
    let mut h = harness();
    choose_grouping(&mut h, "No grouping", "By event");
    h.idle_frame();
    h.idle_frame();

    assert_eq!(h.editor.ui.triggers.grouping, TriggerGrouping::Event);
    assert_eq!(
        h.editor.ui.triggers.last_event_headers,
        vec![
            "When the user clicks Button 1",
            "When the timeline starts",
            "When the user clicks Button 2",
        ]
    );
    // Both btn1 click triggers (indices 0 and 2) are grouped under the first header,
    // preserving their relative order, followed by index 1 and index 3.
    assert_eq!(h.editor.ui.triggers.last_display_order, vec![0, 2, 1, 3]);
    assert!(h.find_text("When the user clicks Button 1").is_some());
}

#[test]
fn m95_t4_one_menu_switches_between_the_groupings() {
    let mut h = harness();

    choose_grouping(&mut h, "No grouping", "By event");
    assert_eq!(h.editor.ui.triggers.grouping, TriggerGrouping::Event);

    choose_grouping(&mut h, "By event", "By object");
    assert_eq!(h.editor.ui.triggers.grouping, TriggerGrouping::Object);
    assert!(h.editor.ui.triggers.last_event_headers.is_empty());

    choose_grouping(&mut h, "By object", "No grouping");
    assert_eq!(h.editor.ui.triggers.grouping, TriggerGrouping::None);
    assert_eq!(h.editor.ui.triggers.last_display_order, vec![0, 1, 2, 3]);
}

#[test]
fn m95_t4_group_by_event_keeps_run_order_and_course_unchanged() {
    let mut h = harness();
    let rev_before = h.editor.session.revision;
    let triggers_before = h
        .editor
        .session
        .course
        .slide("s1")
        .expect("s1")
        .triggers
        .clone();
    let json_before = h
        .editor
        .session
        .course
        .to_json()
        .expect("course to_json before");

    choose_grouping(&mut h, "No grouping", "By event");
    h.idle_frame();
    h.idle_frame();

    assert_eq!(h.editor.session.revision, rev_before);
    assert_eq!(
        h.editor.session.course.slide("s1").expect("s1").triggers,
        triggers_before
    );
    let json_after = h
        .editor
        .session
        .course
        .to_json()
        .expect("course to_json after");
    assert_eq!(json_after, json_before);
}

#[test]
fn m95_t4_group_by_event_remembered_across_slide_switches() {
    let mut h = harness();
    choose_grouping(&mut h, "No grouping", "By event");
    h.idle_frame();
    assert_eq!(h.editor.ui.triggers.grouping, TriggerGrouping::Event);

    h.editor.selection.slide = "s2".into();
    h.idle_frame();
    h.idle_frame();
    assert_eq!(h.editor.ui.triggers.grouping, TriggerGrouping::Event);
    assert!(h.editor.ui.triggers.last_event_headers.is_empty());

    h.editor.selection.slide = "s1".into();
    h.idle_frame();
    h.idle_frame();
    assert_eq!(h.editor.ui.triggers.grouping, TriggerGrouping::Event);
    assert_eq!(h.editor.ui.triggers.last_event_headers.len(), 3);
}

#[test]
fn m95_t4_drag_reorder_within_event_group_works() {
    let mut h = TestHarness::new_with_size(course_with_shared_events(), (1280.0, 1200.0));
    h.editor.ui.timeline.panel_height = 420.0;
    h.editor.selection.slide = "s1".into();
    h.editor.selection.layer = None;
    h.editor.selection.object = None;
    h.editor.ui.bottom_tab = BottomTab::Triggers;
    h.idle_frame();
    h.idle_frame();

    choose_grouping(&mut h, "No grouping", "By event");
    h.idle_frame();
    h.idle_frame();

    assert_eq!(h.editor.ui.triggers.grouping, TriggerGrouping::Event);
    assert_eq!(h.editor.ui.triggers.last_display_order, vec![0, 2, 1, 3]);
    assert_eq!(
        h.editor.ui.triggers.last_display_groups,
        vec![vec![0, 2], vec![1], vec![3]]
    );

    let triggers_before = h
        .editor
        .session
        .course
        .slide("s1")
        .expect("s1")
        .triggers
        .clone();
    let rev_before = h.editor.session.revision;

    // 1. Dragging trigger 0 only slightly past its own center (still above trigger 2's center)
    // lands in a visual no-op slot within [0, 2] and must not shuffle triggers across groups.
    let r0 = h.editor.ui.triggers.row_rects[&0];
    let r2 = h.editor.ui.triggers.row_rects[&2];
    let start0 = Pos2::new(r0.min.x + 14.0, r0.center().y);
    let noop_y = r0.max.y - 1.0;
    assert!(noop_y > r0.center().y && noop_y < r2.center().y);
    h.drag_by(
        start0,
        Vec2::new(0.0, noop_y - start0.y),
        4,
        Modifiers::NONE,
    );
    h.idle_frame();
    assert_eq!(h.editor.session.revision, rev_before);
    assert_eq!(
        h.editor.session.course.slide("s1").expect("s1").triggers,
        triggers_before
    );

    // 2. Dragging trigger 0 downward past trigger 2's center paints the drop line at the bottom
    // of group 0 (r2.max.y, above the next group header) and swaps PauseTimeline after
    // ResumeTimeline in one undo step.
    let r0 = h.editor.ui.triggers.row_rects[&0];
    let r2 = h.editor.ui.triggers.row_rects[&2];
    let r1 = h.editor.ui.triggers.row_rects[&1];
    let start0 = Pos2::new(r0.min.x + 14.0, r0.center().y);
    let target_pos = Pos2::new(start0.x, r2.max.y - 2.0);
    assert!(target_pos.y > r2.center().y);
    h.frame(vec![Event::PointerMoved(start0)]);
    h.frame(vec![Event::PointerButton {
        pos: start0,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    }]);
    let shapes = h.frame_shapes(vec![Event::PointerMoved(target_pos)]);
    let accent = coursecraft_render::palette(&h.ctx).accent;
    let drop_line_at_group_end = shapes.iter().any(|cs| {
        matches!(
            &cs.shape,
            egui::epaint::Shape::LineSegment { points, stroke }
                if (stroke.width - 2.0).abs() < 0.01
                    && stroke.color == accent
                    && (points[0].y - r2.max.y).abs() < 1.0
                    && points[0].y < r1.min.y
        )
    });
    assert!(
        drop_line_at_group_end,
        "drop line should sit at row 2's bottom edge ({}), above row 1 ({})",
        r2.max.y, r1.min.y
    );
    h.frame(vec![Event::PointerButton {
        pos: target_pos,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    }]);
    h.idle_frame();

    let s1 = h.editor.session.course.slide("s1").expect("s1");
    let btn1_actions: Vec<&'static str> = s1
        .triggers
        .iter()
        .filter(|t| {
            t.when
                == CourseEvent::Click {
                    object: "btn1".into(),
                }
        })
        .map(|t| match &t.action {
            Action::PauseTimeline { .. } => "pause",
            Action::ResumeTimeline { .. } => "resume",
            _ => "other",
        })
        .collect();
    assert_eq!(btn1_actions, vec!["resume", "pause"]);

    // One undo restores the original trigger order.
    assert!(h.editor.session.undo().is_ok());
    h.idle_frame();
    assert_eq!(
        h.editor.session.course.slide("s1").expect("s1").triggers,
        triggers_before
    );

    // 3. Selecting triggers from two different event groups (0 and 1) must not start a
    // cross-group drag.
    let list_rect = h.editor.ui.triggers.list_rect.expect("list_rect");
    let r0 = h.editor.ui.triggers.row_rects[&0];
    let p0 = Pos2::new(r0.min.x + 14.0, r0.center().y);
    h.click_at(p0);
    h.scroll_over(list_rect.center(), -80.0);
    h.idle_frame();
    let r1 = h.editor.ui.triggers.row_rects[&1];
    let p1 = Pos2::new(r1.min.x + 14.0, r1.center().y);
    assert!(
        list_rect.contains(p1),
        "expected row 1 ({r1:?}) to be visible inside list_rect ({list_rect:?})"
    );
    h.click_at_with(p1, Modifiers::COMMAND);
    h.idle_frame();
    assert_eq!(
        h.editor
            .ui
            .triggers
            .selected_rows
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        vec![0, 1]
    );

    h.scroll_over(list_rect.center(), 80.0);
    h.idle_frame();
    let r0 = h.editor.ui.triggers.row_rects[&0];
    let r2 = h.editor.ui.triggers.row_rects[&2];
    let p0 = Pos2::new(r0.min.x + 14.0, r0.center().y);
    let rev_cross = h.editor.session.revision;
    h.frame(vec![Event::PointerMoved(p0)]);
    h.frame(vec![Event::PointerButton {
        pos: p0,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    }]);
    assert!(
        h.editor.ui.triggers.active_row_drag.is_none(),
        "cross-group selection must not start a drag"
    );
    let drag_end = Pos2::new(p0.x, r2.max.y - 2.0);
    h.frame(vec![Event::PointerMoved(drag_end)]);
    h.frame(vec![Event::PointerButton {
        pos: drag_end,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    }]);
    h.idle_frame();
    assert_eq!(h.editor.session.revision, rev_cross);
    assert_eq!(
        h.editor.session.course.slide("s1").expect("s1").triggers,
        triggers_before
    );
}
