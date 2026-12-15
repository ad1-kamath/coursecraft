//! M97 T1: Preview and web player agree on dialog layers, and Escape closes the
//! dialog instead of the Preview window.

use crate::test_harness::TestHarness;
use coursecraft_course::Course;
use coursecraft_logic::{Input, Player};
use coursecraft_render::{
    AccessRole, FocusTarget, PlayerFrame, ThemeMode, Visual, build_access_tree, compose,
    dialog_scrim_color,
};
use egui::{Event, Key, Modifiers, PointerButton, Pos2, pos2};

fn dialog_course() -> Course {
    let json = r#"{
        "schema_version": 1,
        "id": "m97-t1-preview-dialog",
        "title": "M97 T1 Preview Dialog",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 60000,
                "objects": [
                    {
                        "id": "base_first",
                        "kind": { "type": "button", "label": "First" },
                        "frame": { "x": 100.0, "y": 20.0, "w": 200.0, "h": 50.0 }
                    },
                    {
                        "id": "open",
                        "kind": { "type": "button", "label": "Open dialog" },
                        "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 60.0 }
                    }
                ],
                "layers": [{
                    "id": "dlg",
                    "name": "Confirm action",
                    "presentation": "dialog",
                    "hide_other_layers": false,
                    "dialog_label": "dlg_title",
                    "dialog_description": "dlg_desc",
                    "objects": [
                        {
                            "id": "dlg_title",
                            "kind": { "type": "text", "text": "Are you sure?" },
                            "frame": { "x": 300.0, "y": 200.0, "w": 400.0, "h": 40.0 }
                        },
                        {
                            "id": "dlg_desc",
                            "kind": { "type": "text", "text": "This cannot be undone." },
                            "frame": { "x": 300.0, "y": 250.0, "w": 400.0, "h": 40.0 }
                        },
                        {
                            "id": "dlg_ok",
                            "kind": { "type": "button", "label": "OK" },
                            "frame": { "x": 300.0, "y": 320.0, "w": 120.0, "h": 50.0 }
                        }
                    ]
                }],
                "triggers": [{
                    "when": { "event": "click", "object": "open" },
                    "action": { "action": "show_layer", "layer": "dlg" }
                }]
            }]
        }]
    }"#;
    Course::from_json(json).expect("valid course")
}

fn preview_player(preview: &crate::Preview) -> Player<'_> {
    let state = preview.state.clone().expect("preview state");
    Player::resume(&preview.course, state).expect("resume preview player")
}

#[test]
fn m97_t1_preview_and_web_player_agree_on_dialog_layer_and_esc() {
    let course = dialog_course();
    let mut h = TestHarness::new_with_theme(course.clone(), (1280.0, 800.0), ThemeMode::Dark);
    h.editor.open_preview();
    for _ in 0..3 {
        h.idle_frame();
    }
    let preview_pt = |h: &TestHarness, sx: f32, sy: f32| -> Pos2 {
        h.editor
            .preview
            .as_ref()
            .and_then(|p| p.view.last_transform())
            .expect("preview transform")
            .to_screen_pos(pos2(sx, sy))
    };
    let open_pt = preview_pt(&h, 200.0, 130.0);
    let button = |pressed: bool| Event::PointerButton {
        pos: open_pt,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    h.frame(vec![Event::PointerMoved(open_pt)]);
    h.frame(vec![button(true)]);
    h.frame(vec![button(false)]);
    h.idle_frame();
    h.idle_frame();

    let preview = h.editor.preview.as_ref().expect("preview open");
    let preview_logic = preview_player(preview);
    assert_eq!(
        preview_logic.active_dialog_layer_id(),
        Some("dlg"),
        "clicking the opener opens the dialog layer in Preview"
    );
    assert!(
        preview.view.last_items().iter().any(|item| matches!(
            item.visual,
            Visual::DialogScrim { color }
                if color == dialog_scrim_color(&preview.course.theme.player)
        )),
        "Preview draws the same theme-aware dialog scrim as the web player"
    );
    let preview_tree = build_access_tree(
        &preview_logic,
        &preview.frame,
        preview.view.last_items(),
        false,
        false,
    );
    assert!(
        !preview_tree
            .nodes
            .iter()
            .any(|node| node.key.starts_with("chrome:")),
        "player chrome is disabled while the dialog is open"
    );
    let dialog = preview_tree
        .nodes
        .iter()
        .find(|node| node.role == AccessRole::Dialog)
        .expect("dialog node in Preview");
    assert_eq!(dialog.label, "Confirm action");
    assert!(dialog.labelled_by.is_some());
    assert!(dialog.described_by.is_some());

    let mut web_player = Player::new(&course).expect("web player");
    web_player.handle(&Input::Start);
    web_player.handle(&Input::Click {
        object: "open".into(),
    });
    assert_eq!(web_player.active_dialog_layer_id(), Some("dlg"));
    let mut web_frame = PlayerFrame::new();
    web_frame.sync_focus(&web_player, false, false);
    let web_items = compose(&web_player);
    let web_tree = build_access_tree(&web_player, &web_frame, &web_items, false, false);
    assert!(
        web_tree
            .nodes
            .iter()
            .any(|node| node.role == AccessRole::Dialog),
        "web player access tree has the dialog"
    );
    assert_eq!(
        preview_tree, web_tree,
        "Preview and web player must expose the same dialog AccessTree"
    );
    assert_eq!(
        preview.frame.focus().list(),
        web_frame.focus().list(),
        "Preview and web player must agree on dialog focus stops"
    );
    assert_eq!(
        preview.frame.focus().focused(),
        web_frame.focus().focused(),
        "Preview and web player must agree on the focused dialog control"
    );

    h.press(Key::Escape, Modifiers::NONE);
    h.idle_frame();
    h.idle_frame();
    assert!(
        h.editor.preview.is_some(),
        "Escape while a dialog layer is open must not close the Preview window"
    );
    let preview = h.editor.preview.as_ref().expect("preview open");
    let preview_logic = preview_player(preview);
    assert!(
        !preview_logic.dialog_layer_open(),
        "Escape closes the dialog layer in Preview"
    );
    assert!(
        !preview
            .view
            .last_items()
            .iter()
            .any(|item| matches!(item.visual, Visual::DialogScrim { .. })),
        "the scrim disappears after Escape closes the dialog"
    );
    assert_eq!(
        preview.frame.focus().focused(),
        Some(&FocusTarget::Object("open".into())),
        "focus returns to the object that opened the dialog"
    );
}
