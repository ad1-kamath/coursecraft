use crate::EditorRequest;
use crate::ribbon::shortcut_of;
use crate::ribbon::spec::{Action, UiAction};
use crate::shortcuts::{ShortcutAction, build_shortcut_groups, shortcut_for_action};
use crate::test_harness::TestHarness;
use coursecraft_course::{Course, ObjectKind};
use coursecraft_render::SlideTransform;
use egui::{Key, Modifiers, pos2};

fn make_course() -> Course {
    serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m94-t4-shortcuts",
        "title": "M94 T4 Shortcuts",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "scene-1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": []
            }]
        }]
    }))
    .expect("valid course")
}

fn press_cmd(h: &mut TestHarness, key: Key) -> Vec<EditorRequest> {
    h.frame(vec![egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::COMMAND,
    }])
}

#[test]
fn m94_t4_ctrl_t_with_pointer_over_canvas_places_at_pointer_and_starts_typing() {
    let mut h = TestHarness::new_with_size(make_course(), (1280.0, 720.0));
    h.idle_frame();
    h.idle_frame();

    let slide_rect = h.editor.ui.last_slide_rect.expect("slide_rect");
    let canvas_rect = h.editor.ui.last_canvas_rect.expect("canvas_rect");
    let t = SlideTransform::fit(slide_rect, h.editor.session.course.slide_size).expect("transform");

    let target_screen =
        slide_rect.min + egui::vec2(slide_rect.width() * 0.25, slide_rect.height() * 0.3);
    assert!(canvas_rect.contains(target_screen));
    let expected_slide_pos = t.to_slide_pos(target_screen);

    h.hover_at(target_screen);
    let undo_before = h.editor.session.undo_len();
    let _ = press_cmd(&mut h, Key::T);

    assert_eq!(h.editor.session.undo_len(), undo_before + 1);
    let slide = h.editor.session.course.slide("s1").expect("slide");
    assert_eq!(slide.objects.len(), 1);
    let obj = &slide.objects[0];
    assert!(matches!(obj.kind, ObjectKind::Text { .. }));
    assert!(
        (obj.frame.x - expected_slide_pos.x).abs() <= 4.0,
        "expected x near {}, got {}",
        expected_slide_pos.x,
        obj.frame.x
    );
    assert!(
        (obj.frame.y + obj.frame.h * 0.5 - expected_slide_pos.y).abs() <= 4.0,
        "expected vertical centre near {}, got {}",
        expected_slide_pos.y,
        obj.frame.y + obj.frame.h * 0.5
    );
    let inline = h
        .editor
        .ui
        .inline_edit
        .as_ref()
        .expect("inline edit should start immediately");
    assert_eq!(inline.object, obj.id);
}

#[test]
fn m94_t4_ctrl_t_with_pointer_outside_canvas_places_at_slide_center() {
    let mut h = TestHarness::new_with_size(make_course(), (1280.0, 720.0));
    h.idle_frame();
    h.idle_frame();

    // Hover in the top-left corner outside the canvas.
    h.hover_at(pos2(8.0, 8.0));
    let _ = press_cmd(&mut h, Key::T);

    let slide = h.editor.session.course.slide("s1").expect("slide");
    assert_eq!(slide.objects.len(), 1);
    let obj = &slide.objects[0];
    let center_x = obj.frame.x + obj.frame.w * 0.5;
    let center_y = obj.frame.y + obj.frame.h * 0.5;
    assert!(
        (center_x - 640.0).abs() <= 2.0,
        "expected horizontal centre near 640, got {center_x}"
    );
    assert!(
        (center_y - 360.0).abs() <= 2.0,
        "expected vertical centre near 360, got {center_y}"
    );
    assert!(
        h.editor.ui.inline_edit.is_some(),
        "inline edit should start immediately"
    );
}

#[test]
fn m94_t4_ctrl_t_zoomed_in_pointer_over_inspector_places_at_slide_center() {
    let mut h = TestHarness::new_with_size(make_course(), (1280.0, 720.0));
    h.editor.ui.zoom = crate::canvas::ZoomLevel::Percent200;
    h.idle_frame();
    h.idle_frame();

    let inspector_pos = pos2(1240.0, 360.0);
    let canvas_rect = h.editor.ui.last_canvas_rect.expect("canvas_rect");
    assert!(
        !canvas_rect.contains(inspector_pos),
        "clipped canvas_rect {canvas_rect:?} must not overlap right inspector at {inspector_pos:?}"
    );

    h.hover_at(inspector_pos);
    let _ = press_cmd(&mut h, Key::T);

    let slide = h.editor.session.course.slide("s1").expect("slide");
    assert_eq!(slide.objects.len(), 1);
    let obj = &slide.objects[0];
    let center_x = obj.frame.x + obj.frame.w * 0.5;
    let center_y = obj.frame.y + obj.frame.h * 0.5;
    assert!(
        (center_x - 640.0).abs() <= 2.0,
        "expected horizontal centre near 640, got {center_x}"
    );
    assert!(
        (center_y - 360.0).abs() <= 2.0,
        "expected vertical centre near 360, got {center_y}"
    );
    assert!(
        h.editor.ui.inline_edit.is_some(),
        "inline edit should start immediately"
    );
}

#[test]
fn m94_t4_ctrl_j_opens_picture_picker() {
    let mut h = TestHarness::new_with_size(make_course(), (1280.0, 720.0));
    h.idle_frame();

    let reqs = press_cmd(&mut h, Key::J);
    assert!(
        reqs.iter().any(|r| matches!(r, EditorRequest::PickImage)),
        "expected EditorRequest::PickImage, got {reqs:?}"
    );
}

#[test]
fn m94_t4_shortcuts_ignored_while_typing_in_inline_text_or_text_field() {
    let mut h = TestHarness::new_with_size(make_course(), (1280.0, 720.0));
    h.idle_frame();

    // 1. Insert a text box so inline_edit becomes active.
    let _ = press_cmd(&mut h, Key::T);
    assert!(h.editor.ui.inline_edit.is_some());
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().objects.len(),
        1
    );

    // While inline_edit is active, Ctrl+T and Ctrl+J must be ignored.
    let reqs_t = press_cmd(&mut h, Key::T);
    let reqs_j = press_cmd(&mut h, Key::J);
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().objects.len(),
        1,
        "Ctrl+T must not insert another text box during inline edit"
    );
    assert!(
        !reqs_t.iter().any(|r| matches!(r, EditorRequest::PickImage))
            && !reqs_j.iter().any(|r| matches!(r, EditorRequest::PickImage)),
        "Ctrl+J must not open picture picker during inline edit"
    );

    // Commit inline edit, then focus the non-modal Slide title field in the inspector
    // (no modal or soft dialog open) and verify Ctrl+T / Ctrl+J are ignored.
    h.press(Key::Escape, Modifiers::NONE);
    assert!(h.editor.ui.inline_edit.is_none());

    h.editor.ui.properties_tab = crate::PropertiesTab::Slide;
    h.idle_frame();
    let title_field = h
        .find_text("Slide title")
        .map(|p| p + egui::vec2(110.0, 0.0))
        .expect("Slide title field");
    h.click_at(title_field);
    h.idle_frame();
    assert!(
        h.ctx.egui_wants_keyboard_input(),
        "Slide title field should own keyboard focus"
    );
    assert!(
        !h.editor.edit_keys_blocked() && !h.editor.soft_dialog_open(),
        "no modal or soft dialog should be open when testing text-field focus guard"
    );

    let count_before = h.editor.session.course.slide("s1").unwrap().objects.len();
    let _ = press_cmd(&mut h, Key::T);
    let reqs_j2 = press_cmd(&mut h, Key::J);
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().objects.len(),
        count_before,
        "Ctrl+T must not insert a text box while a text field has focus"
    );
    assert!(
        !reqs_j2
            .iter()
            .any(|r| matches!(r, EditorRequest::PickImage)),
        "Ctrl+J must not fire while a text field has focus"
    );
}

#[test]
fn m94_t4_shortcuts_appear_in_cheat_sheet_menus_and_ribbon_tooltips() {
    assert_eq!(shortcut_for_action(ShortcutAction::InsertTextBox), "Ctrl+T");
    assert_eq!(shortcut_for_action(ShortcutAction::InsertPicture), "Ctrl+J");
    // Existing shortcuts must remain unchanged.
    assert_eq!(shortcut_for_action(ShortcutAction::CommandSearch), "Ctrl+K");
    assert_eq!(shortcut_for_action(ShortcutAction::PreviewThisSlide), "F12");
    assert_eq!(
        shortcut_for_action(ShortcutAction::PreviewFromHere),
        "Ctrl+F12"
    );
    assert_eq!(
        shortcut_for_action(ShortcutAction::PreviewWholeCourse),
        "Shift+F12"
    );

    assert_eq!(shortcut_of(Action::Ui(UiAction::TextBox)), Some("Ctrl+T"));
    assert_eq!(shortcut_of(Action::Ui(UiAction::Picture)), Some("Ctrl+J"));

    let groups = build_shortcut_groups();
    assert!(
        groups.iter().any(|g| {
            g.items.iter().any(|row| {
                row.action == "Insert text box / picture"
                    && row.shortcut.contains("Ctrl+T")
                    && row.shortcut.contains("Ctrl+J")
            })
        }),
        "cheat sheet must include Insert text box / picture with Ctrl+T and Ctrl+J"
    );

    // Verify ? dialog renders the row at both 1440x900 and 1280x720.
    for size in [(1440.0, 900.0), (1280.0, 720.0)] {
        let mut h = TestHarness::new_with_size(make_course(), size);
        h.editor.ui.show_shortcuts_dialog = true;
        h.idle_frame();
        h.idle_frame();
        assert!(
            h.find_text("Insert text box / picture").is_some(),
            "shortcuts dialog at {size:?} must show Insert text box / picture"
        );
    }

    // Verify Insert menu shows Text box and Image with their shortcuts when menu bar is shown.
    let mut h = TestHarness::new_with_size(make_course(), (1280.0, 720.0));
    h.idle_frame();
    let insert_pos = h.find_text("Insert").expect("Insert menu");
    h.click_at(insert_pos);
    h.idle_frame();
    assert!(
        h.find_text("Text box").is_some(),
        "Insert menu has Text box"
    );
    assert!(h.find_text("Image").is_some(), "Insert menu has Image");
    let expected_t = crate::menu::shortcut_label(&h.ctx, "Ctrl+T");
    let expected_j = crate::menu::shortcut_label(&h.ctx, "Ctrl+J");
    assert!(
        h.find_text(&expected_t).is_some(),
        "Insert menu must show {expected_t}"
    );
    assert!(
        h.find_text(&expected_j).is_some(),
        "Insert menu must show {expected_j}"
    );
}
