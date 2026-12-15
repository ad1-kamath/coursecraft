//! M95 T1: Multi-select triggers in the Triggers panel.

use crate::BottomTab;
use crate::test_harness::TestHarness;
use coursecraft_course::Course;
use egui::{Key, Modifiers, Pos2};

fn course_with_four_triggers() -> Course {
    serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m95-t1",
        "title": "M95 T1",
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
    let mut h = TestHarness::new(course_with_four_triggers());
    h.editor.selection.slide = "s1".into();
    h.editor.selection.layer = None;
    h.editor.selection.object = None;
    h.editor.ui.bottom_tab = BottomTab::Triggers;
    h.idle_frame();
    h.idle_frame();
    h
}

fn row_click_pos(h: &TestHarness, idx: usize) -> Pos2 {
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

#[test]
fn m95_t1_shift_click_selects_range_and_ctrl_click_toggles() {
    let mut h = harness();

    let p0 = row_click_pos(&h, 0);
    h.click_at(p0);
    assert_eq!(
        h.editor
            .ui
            .triggers
            .selected_rows
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        vec![0]
    );

    let p2 = row_click_pos(&h, 2);
    h.click_at_with(p2, Modifiers::SHIFT);
    assert_eq!(
        h.editor
            .ui
            .triggers
            .selected_rows
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        vec![0, 1, 2]
    );

    let p1 = row_click_pos(&h, 1);
    h.click_at_with(p1, Modifiers::COMMAND);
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

    h.click_at(p1);
    assert_eq!(
        h.editor
            .ui
            .triggers
            .selected_rows
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        vec![1]
    );
}

#[test]
fn m95_t1_delete_and_backspace_remove_selected_in_one_undo() {
    let mut h = harness();
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers.len(),
        4
    );

    // Select rows 0 and 2, then press Delete.
    h.click_at(row_click_pos(&h, 0));
    h.click_at_with(row_click_pos(&h, 2), Modifiers::COMMAND);
    assert!(h.editor.ui.triggers.list_focused);

    h.press(Key::Delete, Modifiers::NONE);
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers.len(),
        2
    );

    // Single undo restores both deleted triggers.
    h.editor.session.undo().expect("undo delete");
    h.idle_frame();
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers.len(),
        4
    );

    // Select rows 1 and 2, then press Backspace.
    h.click_at(row_click_pos(&h, 1));
    h.click_at_with(row_click_pos(&h, 2), Modifiers::COMMAND);
    h.press(Key::Backspace, Modifiers::NONE);
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers.len(),
        2
    );

    h.editor.session.undo().expect("undo backspace");
    h.idle_frame();
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers.len(),
        4
    );
}

#[test]
fn m95_t1_copy_selected_triggers_preserves_order_and_pastes() {
    let mut h = harness();
    let expected_first = h.editor.session.course.slide("s1").unwrap().triggers[0].clone();
    let expected_third = h.editor.session.course.slide("s1").unwrap().triggers[2].clone();

    h.click_at(row_click_pos(&h, 0));
    h.click_at_with(row_click_pos(&h, 2), Modifiers::COMMAND);
    h.copy();
    assert_eq!(
        h.editor.ui.copied_triggers,
        vec![expected_first, expected_third]
    );

    // Paste triggers via the toolbar button.
    let paste_pos = h
        .find_text("Paste triggers")
        .expect("Paste triggers button");
    h.click_at(paste_pos);
    let triggers = &h.editor.session.course.slide("s1").unwrap().triggers;
    assert_eq!(triggers.len(), 6);
    assert_eq!(triggers[4], triggers[0]);
    assert_eq!(triggers[5], triggers[2]);
}

#[test]
fn m95_t1_keyboard_arrows_and_shift_arrows_move_and_extend_selection() {
    let mut h = harness();

    h.click_at(row_click_pos(&h, 0));
    assert!(h.editor.ui.triggers.list_focused);

    h.press(Key::ArrowDown, Modifiers::NONE);
    assert_eq!(
        h.editor
            .ui
            .triggers
            .selected_rows
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        vec![1]
    );

    h.press(Key::ArrowDown, Modifiers::SHIFT);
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

    h.press(Key::ArrowUp, Modifiers::SHIFT);
    assert_eq!(
        h.editor
            .ui
            .triggers
            .selected_rows
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        vec![1]
    );

    h.press(Key::ArrowUp, Modifiers::NONE);
    assert_eq!(
        h.editor
            .ui
            .triggers
            .selected_rows
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        vec![0]
    );
}

#[test]
fn m95_t1_screen_reader_reports_selected_count() {
    let mut h = harness();
    h.click_at(row_click_pos(&h, 0));
    h.click_at_with(row_click_pos(&h, 1), Modifiers::SHIFT);
    h.idle_frame();

    let has_count_label = h.last_widgets.iter().any(|w| {
        w.label
            .as_deref()
            .is_some_and(|l| l.contains("2 triggers selected"))
    });
    assert!(
        has_count_label,
        "expected screen reader widgets to report '2 triggers selected'"
    );
}
