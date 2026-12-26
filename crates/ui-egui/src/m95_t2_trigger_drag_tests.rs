//! M95 T2: Drag triggers into order (and multi-select Move Up / Move Down).

use crate::BottomTab;
use crate::test_harness::TestHarness;
use coursecraft_course::{Action, Course, Trigger};
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Vec2};

fn course_with_owners() -> Course {
    serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m95-t2",
        "title": "M95 T2",
        "slide_size": { "w": 1280, "h": 720 },
        "masters": [{
            "id": "m1",
            "title": "Master 1",
            "duration_ms": 5000,
            "objects": [
                {
                    "id": "ma",
                    "name": "MasterBtn",
                    "kind": {
                        "type": "shape",
                        "shape": "rectangle",
                        "fill": "#2563EB",
                        "text": { "text": "MasterBtn" }
                    },
                    "frame": { "x": 100.0, "y": 100.0, "w": 160.0, "h": 80.0 }
                }
            ],
            "triggers": [
                { "when": { "event": "click", "object": "ma" }, "action": { "action": "pause_timeline" } },
                { "when": { "event": "hover_start", "object": "ma" }, "action": { "action": "resume_timeline" } },
                { "when": { "event": "hover_end", "object": "ma" }, "action": { "action": "change_state", "object": "ma", "state": "Hidden" } }
            ]
        }],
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
                            "id": "a",
                            "name": "Alpha",
                            "kind": {
                                "type": "shape",
                                "shape": "rectangle",
                                "fill": "#2563EB",
                                "text": { "text": "Alpha" }
                            },
                            "frame": { "x": 100.0, "y": 100.0, "w": 160.0, "h": 80.0 }
                        },
                        {
                            "id": "b",
                            "name": "Beta",
                            "kind": {
                                "type": "shape",
                                "shape": "rectangle",
                                "fill": "#2563EB",
                                "text": { "text": "Beta" }
                            },
                            "frame": { "x": 400.0, "y": 100.0, "w": 160.0, "h": 80.0 }
                        }
                    ],
                    "triggers": [
                        {
                            "when": { "event": "click", "object": "a" },
                            "action": { "action": "pause_timeline" }
                        },
                        {
                            "when": { "event": "click", "object": "b" },
                            "action": { "action": "resume_timeline" }
                        },
                        {
                            "when": { "event": "hover_start", "object": "a" },
                            "action": { "action": "change_state", "object": "b", "state": "Hidden" }
                        },
                        {
                            "when": { "event": "hover_end", "object": "b" },
                            "action": { "action": "change_state", "object": "a", "state": "Normal" }
                        }
                    ],
                    "layers": [{
                        "id": "l1",
                        "name": "Layer 1",
                        "duration_ms": 5000,
                        "objects": [
                            {
                                "id": "la",
                                "name": "LayerBtn",
                                "kind": {
                                    "type": "shape",
                                    "shape": "rectangle",
                                    "fill": "#2563EB",
                                    "text": { "text": "LayerBtn" }
                                },
                                "frame": { "x": 120.0, "y": 120.0, "w": 160.0, "h": 80.0 }
                            }
                        ],
                        "triggers": [
                            { "when": { "event": "click", "object": "la" }, "action": { "action": "pause_timeline" } },
                            { "when": { "event": "hover_start", "object": "la" }, "action": { "action": "resume_timeline" } },
                            { "when": { "event": "hover_end", "object": "la" }, "action": { "action": "hide_layer", "layer": "l1" } }
                        ]
                    }]
                },
                {
                    "id": "s2",
                    "title": "Slide 2",
                    "duration_ms": 5000,
                    "objects": [],
                    "triggers": [
                        { "when": { "event": "timeline_starts" }, "action": { "action": "pause_timeline" } }
                    ]
                }
            ]
        }]
    }))
    .expect("course")
}

fn harness() -> TestHarness {
    let mut h = TestHarness::new_with_size(course_with_owners(), (1280.0, 1600.0));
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

fn row_drag_pos(h: &TestHarness, idx: usize) -> Pos2 {
    let rect = h
        .editor
        .ui
        .triggers
        .row_rects
        .get(&idx)
        .copied()
        .expect("row rect");
    Pos2::new(rect.min.x + 80.0, rect.center().y)
}

fn action_tags(triggers: &[Trigger]) -> Vec<&'static str> {
    triggers
        .iter()
        .map(|t| match &t.action {
            Action::PauseTimeline { .. } => "pause",
            Action::ResumeTimeline { .. } => "resume",
            Action::ChangeState { state, .. } if state == "Hidden" => "hidden",
            Action::ChangeState { .. } => "normal",
            Action::HideLayer { .. } => "hide_layer",
            _ => "other",
        })
        .collect()
}

#[test]
fn m95_t2_single_row_drag_reorders_and_persists_in_course_json() {
    let mut h = harness();
    // Delete trigger 3 so we have 3 triggers [0, 1, 2] -> ["pause", "resume", "hidden"].
    assert!(
        h.editor
            .run(
                "trigger.delete",
                serde_json::json!({ "slide": "s1", "index": 3 })
            )
            .is_some()
    );
    h.idle_frame();

    let p0 = row_drag_pos(&h, 0);
    let r2 = h.editor.ui.triggers.row_rects[&2];
    let drop_y = r2.center().y + 2.0;
    h.drag_by(p0, Vec2::new(0.0, drop_y - p0.y), 4, Modifiers::NONE);
    h.idle_frame();

    let s1 = h.editor.session.course.slide("s1").expect("s1");
    assert_eq!(action_tags(&s1.triggers), vec!["resume", "hidden", "pause"]);

    let json = h.editor.session.course.to_json().expect("to_json");
    let reloaded = Course::from_json(&json).expect("from_json");
    let reloaded_s1 = reloaded.slide("s1").expect("reloaded s1");
    assert_eq!(
        action_tags(&reloaded_s1.triggers),
        vec!["resume", "hidden", "pause"]
    );

    assert!(h.editor.session.undo().is_ok());
    let s1_after_undo = h.editor.session.course.slide("s1").expect("s1");
    assert_eq!(
        action_tags(&s1_after_undo.triggers),
        vec!["pause", "resume", "hidden"]
    );
}

#[test]
fn m95_t2_multi_row_drag_reorders_in_one_undo() {
    let mut h = harness();
    // Select {0, 2} of [pause, resume, hidden, normal].
    h.click_at(row_drag_pos(&h, 0));
    h.click_at_with(row_drag_pos(&h, 2), Modifiers::COMMAND);
    h.idle_frame();
    assert_eq!(
        h.editor
            .ui
            .triggers
            .selected_rows
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        vec![0, 2]
    );

    h.scroll_over(row_drag_pos(&h, 0), -50.0);
    h.idle_frame();
    let p2 = row_drag_pos(&h, 2);
    let r3 = h.editor.ui.triggers.row_rects[&3];
    let drop_y = r3.center().y + 2.0;
    h.drag_by(p2, Vec2::new(0.0, drop_y - p2.y), 4, Modifiers::NONE);
    h.idle_frame();

    let s1 = h.editor.session.course.slide("s1").expect("s1");
    assert_eq!(
        action_tags(&s1.triggers),
        vec!["resume", "normal", "pause", "hidden"]
    );
    assert_eq!(
        h.editor
            .ui
            .triggers
            .selected_rows
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        vec![2, 3]
    );

    // One undo restores all 4 triggers to their original order.
    assert!(h.editor.session.undo().is_ok());
    let s1_after_undo = h.editor.session.course.slide("s1").expect("s1");
    assert_eq!(
        action_tags(&s1_after_undo.triggers),
        vec!["pause", "resume", "hidden", "normal"]
    );
}

#[test]
fn m95_t2_drop_outside_owner_cancels_without_changes() {
    let mut h = harness();
    let rev_before = h.editor.session.revision;
    let p0 = row_drag_pos(&h, 0);

    // Drag well outside the Triggers list area (above into the canvas).
    h.drag_by(p0, Vec2::new(0.0, -300.0), 4, Modifiers::NONE);
    h.idle_frame();

    assert_eq!(h.editor.session.revision, rev_before);
    let s1 = h.editor.session.course.slide("s1").expect("s1");
    assert_eq!(
        action_tags(&s1.triggers),
        vec!["pause", "resume", "hidden", "normal"]
    );

    // Also verify switching owner mid-drag cancels the active drag with no move.
    h.frame(vec![Event::PointerMoved(p0)]);
    h.frame(vec![Event::PointerButton {
        pos: p0,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    }]);
    h.frame(vec![Event::PointerMoved(p0 + Vec2::new(0.0, 40.0))]);
    assert!(h.editor.ui.triggers.active_row_drag.is_some());

    h.editor.selection.slide = "s2".into();
    h.idle_frame();
    assert!(h.editor.ui.triggers.active_row_drag.is_none());
    assert_eq!(h.editor.session.revision, rev_before);
}

#[test]
fn m95_t2_drag_works_on_layer_and_master_owners() {
    let mut h = harness();

    // 1. Layer owner on s1/l1
    h.editor.selection.layer = Some("l1".into());
    h.idle_frame();
    h.idle_frame();
    let p0 = row_drag_pos(&h, 0);
    let r2 = h.editor.ui.triggers.row_rects[&2];
    h.drag_by(
        p0,
        Vec2::new(0.0, (r2.max.y - 2.0) - p0.y),
        4,
        Modifiers::NONE,
    );
    h.idle_frame();
    let l1 = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.layer("l1"))
        .expect("l1");
    assert_eq!(
        action_tags(&l1.triggers),
        vec!["resume", "hide_layer", "pause"]
    );

    // 2. Master owner on m1 in master view
    h.editor.enter_master_view();
    h.editor.ui.bottom_tab = BottomTab::Triggers;
    h.idle_frame();
    h.idle_frame();
    let mp0 = row_drag_pos(&h, 0);
    let mr2 = h.editor.ui.triggers.row_rects[&2];
    h.drag_by(
        mp0,
        Vec2::new(0.0, (mr2.center().y + 2.0) - mp0.y),
        4,
        Modifiers::NONE,
    );
    h.idle_frame();
    let m1 = h.editor.session.course.master("m1").expect("m1");
    assert_eq!(action_tags(&m1.triggers), vec!["resume", "hidden", "pause"]);
}

#[test]
fn m95_t2_move_up_down_buttons_move_multi_selection_in_one_undo() {
    let mut h = harness();
    // Select {0, 1} of [pause, resume, hidden, normal].
    h.click_at(row_drag_pos(&h, 0));
    h.click_at_with(row_drag_pos(&h, 1), Modifiers::COMMAND);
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

    let r1 = h.editor.ui.triggers.row_rects[&1];
    let down_pos = h
        .find_icon_last(coursecraft_render::Icon::ArrowDown)
        .filter(|p| r1.contains(*p))
        .or_else(|| h.find_icon(coursecraft_render::Icon::ArrowDown))
        .expect("Move Down icon");
    h.click_at(down_pos);
    h.idle_frame();

    let s1 = h.editor.session.course.slide("s1").expect("s1");
    assert_eq!(
        action_tags(&s1.triggers),
        vec!["hidden", "pause", "resume", "normal"]
    );
    assert_eq!(
        h.editor
            .ui
            .triggers
            .selected_rows
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        vec![1, 2]
    );

    // One undo restores [pause, resume, hidden, normal].
    assert!(h.editor.session.undo().is_ok());
    let s1 = h.editor.session.course.slide("s1").expect("s1");
    assert_eq!(
        action_tags(&s1.triggers),
        vec!["pause", "resume", "hidden", "normal"]
    );

    // Now select {1, 2} and click Move Up.
    h.click_at(row_drag_pos(&h, 1));
    h.click_at_with(row_drag_pos(&h, 2), Modifiers::COMMAND);
    h.idle_frame();
    let up_pos = h
        .find_icon(coursecraft_render::Icon::ArrowUp)
        .expect("Move Up icon");
    h.click_at(up_pos);
    h.idle_frame();

    let s1 = h.editor.session.course.slide("s1").expect("s1");
    assert_eq!(
        action_tags(&s1.triggers),
        vec!["resume", "hidden", "pause", "normal"]
    );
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

    // One undo restores [pause, resume, hidden, normal].
    assert!(h.editor.session.undo().is_ok());
    let s1 = h.editor.session.course.slide("s1").expect("s1");
    assert_eq!(
        action_tags(&s1.triggers),
        vec!["pause", "resume", "hidden", "normal"]
    );
}

#[test]
fn m95_t2_scrolled_off_row_does_not_capture_drag_above_list() {
    let mut course = course_with_owners();
    // Add enough triggers so the Triggers list scrolls at 1280x720.
    {
        let s1 = course.slide_mut("s1").expect("s1");
        let base = s1.triggers[0].clone();
        for _ in 0..10 {
            s1.triggers.push(base.clone());
        }
    }
    let mut h = TestHarness::new_with_size(course, (1280.0, 720.0));
    h.editor.selection.slide = "s1".into();
    h.editor.selection.layer = None;
    h.editor.selection.object = None;
    h.editor.ui.bottom_tab = BottomTab::Triggers;
    h.idle_frame();
    h.idle_frame();

    let list_rect = h.editor.ui.triggers.list_rect.expect("list_rect");
    // Scroll down until row 0's unclipped rect lies above the visible scroll area.
    h.scroll_over(list_rect.center(), -80.0);
    h.idle_frame();
    let r0 = h.editor.ui.triggers.row_rects[&0];
    let list_rect = h.editor.ui.triggers.list_rect.expect("list_rect");
    assert!(
        r0.center().y < list_rect.min.y,
        "expected row 0 ({r0:?}) to be scrolled above list_rect ({list_rect:?})"
    );

    let rev_before = h.editor.session.revision;
    let before_tags = action_tags(&h.editor.session.course.slide("s1").expect("s1").triggers);

    let hidden_pos = Pos2::new(r0.min.x + 80.0, r0.center().y);
    h.frame(vec![Event::PointerMoved(hidden_pos)]);
    h.frame(vec![Event::PointerButton {
        pos: hidden_pos,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    }]);
    assert!(
        h.editor.ui.triggers.active_row_drag.is_none(),
        "scrolled-off row must not capture a press above the scroll clip rect"
    );
    let inside_pos = list_rect.center();
    h.frame(vec![Event::PointerMoved(inside_pos)]);
    h.frame(vec![Event::PointerButton {
        pos: inside_pos,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    }]);
    h.idle_frame();

    assert!(h.editor.ui.triggers.active_row_drag.is_none());
    assert_eq!(h.editor.session.revision, rev_before);
    assert_eq!(
        action_tags(&h.editor.session.course.slide("s1").expect("s1").triggers),
        before_tags
    );
}

#[test]
fn m95_t2_same_frame_release_uses_release_pointer_and_tab_switch_cancels() {
    let mut h = harness();
    let list_rect = h.editor.ui.triggers.list_rect.expect("list_rect");
    let rev_before = h.editor.session.revision;

    // 1. Move outside list_rect and release in the SAME frame -> must cancel, not commit.
    let p0 = row_drag_pos(&h, 0);
    let r2 = h.editor.ui.triggers.row_rects[&2];
    let inside_drag = Pos2::new(p0.x, r2.center().y + 2.0);
    h.frame(vec![Event::PointerMoved(p0)]);
    h.frame(vec![Event::PointerButton {
        pos: p0,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    }]);
    let shapes = h.frame_shapes(vec![Event::PointerMoved(inside_drag)]);
    let drag = h
        .editor
        .ui
        .triggers
        .active_row_drag
        .as_ref()
        .expect("active drag");
    assert!(drag.moved && drag.over_list);
    let accent = coursecraft_render::palette(&h.ctx).accent;
    let has_clipped_drop_line = shapes.iter().any(|cs| {
        let clipped_to_list = cs.clip_rect.min.y >= list_rect.min.y - 0.5
            && cs.clip_rect.max.y <= list_rect.max.y + 0.5;
        let matches_line = matches!(
            &cs.shape,
            egui::epaint::Shape::LineSegment { stroke, .. }
                if (stroke.width - 2.0).abs() < 0.01 && stroke.color == accent
        );
        clipped_to_list && matches_line
    });
    assert!(
        has_clipped_drop_line,
        "drop line must be painted clipped to list_rect"
    );

    let outside_pos = Pos2::new(p0.x, list_rect.min.y - 120.0);
    h.frame(vec![
        Event::PointerMoved(outside_pos),
        Event::PointerButton {
            pos: outside_pos,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        },
    ]);
    h.idle_frame();
    assert!(h.editor.ui.triggers.active_row_drag.is_none());
    assert_eq!(h.editor.session.revision, rev_before);
    assert_eq!(
        action_tags(&h.editor.session.course.slide("s1").expect("s1").triggers),
        vec!["pause", "resume", "hidden", "normal"]
    );

    // 2. Cross threshold into slot 3 and release in the SAME frame -> commits to release slot.
    let p0 = row_drag_pos(&h, 0);
    let r2 = h.editor.ui.triggers.row_rects[&2];
    let release_slot_pos = Pos2::new(p0.x, r2.center().y + 2.0);
    h.frame(vec![Event::PointerMoved(p0)]);
    h.frame(vec![Event::PointerButton {
        pos: p0,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    }]);
    h.frame(vec![
        Event::PointerMoved(release_slot_pos),
        Event::PointerButton {
            pos: release_slot_pos,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        },
    ]);
    h.idle_frame();
    assert_eq!(
        action_tags(&h.editor.session.course.slide("s1").expect("s1").triggers),
        vec!["resume", "hidden", "pause", "normal"]
    );

    // 3. Hiding the Triggers tab mid-drag and releasing elsewhere cancels cleanly on return.
    let rev_mid = h.editor.session.revision;
    let p0 = row_drag_pos(&h, 0);
    let r2 = h.editor.ui.triggers.row_rects[&2];
    let inside_drag = Pos2::new(p0.x, r2.center().y + 2.0);
    h.frame(vec![Event::PointerMoved(p0)]);
    h.frame(vec![Event::PointerButton {
        pos: p0,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    }]);
    h.frame(vec![Event::PointerMoved(inside_drag)]);
    assert!(
        h.editor
            .ui
            .triggers
            .active_row_drag
            .as_ref()
            .is_some_and(|d| d.moved && d.over_list)
    );
    h.editor.ui.bottom_tab = BottomTab::Timeline;
    h.frame(vec![Event::PointerButton {
        pos: inside_drag,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    }]);
    h.idle_frame();
    h.editor.ui.bottom_tab = BottomTab::Triggers;
    h.idle_frame();
    assert!(h.editor.ui.triggers.active_row_drag.is_none());
    assert_eq!(h.editor.session.revision, rev_mid);
    assert_eq!(
        action_tags(&h.editor.session.course.slide("s1").expect("s1").triggers),
        vec!["resume", "hidden", "pause", "normal"]
    );
}

#[test]
fn m95_t2_keyboard_multi_select_shows_move_buttons_and_moves_in_one_undo() {
    let mut h = harness();
    // Keep the pointer well away from the triggers list (no hover).
    h.frame(vec![Event::PointerMoved(Pos2::new(5.0, 5.0))]);
    h.idle_frame();

    let row0_id = h.editor.ui.triggers.row_ids[&0];
    h.ctx.memory_mut(|m| m.request_focus(row0_id));
    h.idle_frame();

    h.press(Key::ArrowDown, Modifiers::NONE);
    h.idle_frame();
    h.press(Key::ArrowDown, Modifiers::SHIFT);
    h.idle_frame();

    assert_eq!(
        h.editor
            .ui
            .triggers
            .selected_rows
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        vec![1, 2]
    );
    assert_eq!(h.editor.ui.triggers.selection_cursor, Some(2));

    let r2 = h.editor.ui.triggers.row_rects[&2];
    let up_glyph = coursecraft_render::Icon::ArrowUp.codepoint().to_string();
    let down_glyph = coursecraft_render::Icon::ArrowDown.codepoint().to_string();
    let up_pos = h
        .find_text_in(&up_glyph, r2)
        .expect("Move Up icon must be visible on cursor row during keyboard multi-selection");
    assert!(
        h.find_text_in(&down_glyph, r2).is_some(),
        "Move Down icon must be visible on cursor row during keyboard multi-selection"
    );

    h.click_at(up_pos);
    h.idle_frame();

    let s1 = h.editor.session.course.slide("s1").expect("s1");
    assert_eq!(
        action_tags(&s1.triggers),
        vec!["resume", "hidden", "pause", "normal"]
    );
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

    assert!(h.editor.session.undo().is_ok());
    let s1 = h.editor.session.course.slide("s1").expect("s1");
    assert_eq!(
        action_tags(&s1.triggers),
        vec!["pause", "resume", "hidden", "normal"]
    );
}
