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
    // A row takes two lines or more: the list needs more than the default height.
    h.editor.ui.timeline.panel_height = 420.0;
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
    // Click on the row's index column rather than an inline value token.
    Pos2::new(rect.min.x + 20.0, rect.center().y)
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
    let orig = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .triggers
        .clone();
    assert_eq!(orig.len(), 4);

    // Select rows 0 and 2, then press Delete.
    h.click_at(row_click_pos(&h, 0));
    h.click_at_with(row_click_pos(&h, 2), Modifiers::COMMAND);
    assert!(h.editor.ui.triggers.list_focused);

    h.press(Key::Delete, Modifiers::NONE);
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers,
        vec![orig[1].clone(), orig[3].clone()]
    );

    // Single Cmd/Ctrl+Z undo restores both deleted triggers (confirming mouse-click focus
    // does not block shortcuts.rs undo).
    h.press(Key::Z, Modifiers::COMMAND);
    h.idle_frame();
    assert_eq!(h.editor.session.course.slide("s1").unwrap().triggers, orig);

    // Select rows 1 and 2, then press Backspace.
    h.click_at(row_click_pos(&h, 1));
    h.click_at_with(row_click_pos(&h, 2), Modifiers::COMMAND);
    h.press(Key::Backspace, Modifiers::NONE);
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers,
        vec![orig[0].clone(), orig[3].clone()]
    );

    h.press(Key::Z, Modifiers::COMMAND);
    h.idle_frame();
    assert_eq!(h.editor.session.course.slide("s1").unwrap().triggers, orig);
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
    let paste_pos = h.find_text("Paste").expect("Paste triggers button");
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

#[test]
fn m95_t1_keys_blocked_when_file_page_or_soft_dialog_open() {
    let mut h = harness();
    h.click_at(row_click_pos(&h, 0));
    assert!(h.editor.ui.triggers.list_focused);

    h.editor.ui.file_page.open = true;
    h.press(Key::Delete, Modifiers::NONE);
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers.len(),
        4
    );

    h.editor.ui.file_page.open = false;
    h.editor.ui.show_fonts_window = true;
    h.press(Key::Delete, Modifiers::NONE);
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers.len(),
        4
    );
}

#[test]
fn m95_t1_owner_change_clears_focus_and_display_order() {
    let mut h = harness();
    h.click_at(row_click_pos(&h, 0));
    assert!(h.editor.ui.triggers.list_focused);

    h.editor.selection.slide = "s2".into();
    h.press(Key::ArrowDown, Modifiers::NONE);
    assert!(h.editor.ui.triggers.selected_rows.is_empty());
    assert!(!h.editor.ui.triggers.list_focused);
    assert!(h.editor.ui.triggers.last_display_order.is_empty());
}

#[test]
fn m95_t1_filter_prunes_hidden_selection_and_blocks_delete() {
    let mut h = harness();
    h.click_at(row_click_pos(&h, 0));
    assert!(h.editor.ui.triggers.selected_rows.contains(&0));
    assert!(h.editor.ui.triggers.list_focused);

    h.editor.ui.triggers.filter = "Beta".into();
    h.idle_frame();
    assert!(!h.editor.ui.triggers.selected_rows.contains(&0));

    h.press(Key::Delete, Modifiers::NONE);
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers.len(),
        4
    );

    // Filter hiding every row clears selection too.
    h.click_at(row_click_pos(&h, 1));
    assert!(h.editor.ui.triggers.selected_rows.contains(&1));
    h.editor.ui.triggers.filter = "NoSuchTriggerText".into();
    h.idle_frame();
    assert!(h.editor.ui.triggers.selected_rows.is_empty());
    h.press(Key::Delete, Modifiers::NONE);
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().triggers.len(),
        4
    );
}

#[test]
fn m95_t1_arrow_moves_egui_focus_ring_when_row_focused() {
    let mut h = harness();
    let row0_id = *h.editor.ui.triggers.row_ids.get(&0).expect("row 0 id");
    let row1_id = *h.editor.ui.triggers.row_ids.get(&1).expect("row 1 id");
    let row2_id = *h.editor.ui.triggers.row_ids.get(&2).expect("row 2 id");
    assert_ne!(row0_id, row1_id);

    h.ctx.memory_mut(|m| m.request_focus(row0_id));
    h.idle_frame();
    assert_eq!(h.ctx.memory(|m| m.focused()), Some(row0_id));

    h.press(Key::ArrowDown, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(h.ctx.memory(|m| m.focused()), Some(row1_id));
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

    // Consecutive ArrowDown and ArrowUp move focus by exactly one row each time.
    h.press(Key::ArrowDown, Modifiers::NONE);
    assert_eq!(h.ctx.memory(|m| m.focused()), Some(row2_id));
    h.press(Key::ArrowUp, Modifiers::NONE);
    assert_eq!(h.ctx.memory(|m| m.focused()), Some(row1_id));
}

#[test]
fn m95_t1_ctrl_click_sole_selected_row_clears_selection_and_a11y() {
    let mut h = harness();
    let p0 = row_click_pos(&h, 0);
    let row0_id = *h.editor.ui.triggers.row_ids.get(&0).expect("row 0 id");
    h.click_at(p0);
    assert!(h.editor.ui.triggers.selected_rows.contains(&0));

    h.click_at_with(p0, Modifiers::COMMAND);
    assert!(h.editor.ui.triggers.selected_rows.is_empty());

    let raw = h.next_raw_input(vec![]);
    let out = h.ctx.run_ui(raw, |ui| {
        let _ = h.editor.show(ui);
    });
    let update = out
        .platform_output
        .accesskit_update
        .as_ref()
        .expect("accesskit update");
    let row0_node = update
        .nodes
        .iter()
        .find(|(id, _)| id.0 == row0_id.value())
        .map(|(_, n)| n)
        .expect("row 0 accesskit node");
    assert_ne!(row0_node.is_selected(), Some(true));
    assert_ne!(row0_node.toggled(), Some(egui::accesskit::Toggled::True));
    out.drop_without_applying_deltas();
}

#[test]
fn m95_t1_delete_with_empty_selection_does_not_delete_canvas_object() {
    let mut h = harness();
    h.editor.selection.object = Some("a".into());
    h.idle_frame();

    let p0 = row_click_pos(&h, 0);
    h.click_at(p0);
    h.click_at_with(p0, Modifiers::COMMAND);
    assert!(h.editor.ui.triggers.list_focused);
    assert!(h.editor.ui.triggers.selected_rows.is_empty());

    h.press(Key::Delete, Modifiers::NONE);
    let slide = h.editor.session.course.slide("s1").unwrap();
    assert!(
        slide.object("a").is_some(),
        "Delete in focused empty Triggers list must not delete selected canvas object"
    );
    assert_eq!(slide.triggers.len(), 4);
}
