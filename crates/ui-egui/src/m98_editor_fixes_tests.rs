use crate::{EditorRequest, properties::PropertiesTab, test_harness::TestHarness};
use coursecraft_course::{Course, ObjectKind};
use egui::{Key, Modifiers, Pos2};
use serde_json::json;

fn hello_harness() -> TestHarness {
    let course = Course::from_json(include_str!("../../../examples/hello-course/course.json"))
        .expect("hello course");
    let mut h = TestHarness::new_with_size(course, (1440.0, 1500.0));
    h.editor.selection.slide = "s-intro".into();
    h.editor.ui.properties_tab = PropertiesTab::Object;
    h.idle_frame();
    h.idle_frame();
    h
}

fn press_key(h: &mut TestHarness, key: Key, modifiers: Modifiers) -> Vec<EditorRequest> {
    h.frame(vec![egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }])
}

fn slide_to_screen(h: &mut TestHarness, x: f32, y: f32) -> Pos2 {
    if h.editor.ui.last_slide_rect.is_none() {
        h.idle_frame();
    }
    let slide_rect = h.editor.ui.last_slide_rect.expect("slide_rect");
    let scale = slide_rect.width() / h.editor.session.course.slide_size.w as f32;
    egui::pos2(slide_rect.min.x + x * scale, slide_rect.min.y + y * scale)
}

#[test]
fn m98_m16_ctrl_t_and_ctrl_j_blocked_behind_open_tool_windows() {
    type FlagSetter = (&'static str, fn(&mut crate::Editor));
    let setters: [FlagSetter; 6] = [
        ("find.open", |e| e.ui.find.open = true),
        ("show_history", |e| e.ui.show_history = true),
        ("show_validation_window", |e| {
            e.ui.show_validation_window = true;
        }),
        ("show_error_history_window", |e| {
            e.ui.show_error_history_window = true;
        }),
        ("spell_check.open", |e| e.ui.spell_check.open = true),
        ("show_interaction_gallery", |e| {
            e.ui.show_interaction_gallery = true;
        }),
    ];
    for (name, set_open) in setters {
        let mut h = hello_harness();
        let initial_count = h.editor.session.course.scenes[0].slides[0].objects.len();
        set_open(&mut h.editor);
        h.idle_frame();

        h.press(Key::T, Modifiers::COMMAND);
        assert_eq!(
            h.editor.session.course.scenes[0].slides[0].objects.len(),
            initial_count,
            "Cmd+T must be blocked when {name} is open"
        );

        let reqs = press_key(&mut h, Key::J, Modifiers::COMMAND);
        assert!(
            !reqs.iter().any(|r| matches!(r, EditorRequest::PickImage)),
            "Cmd+J must be blocked when {name} is open"
        );
    }
}

/// M16 must not change any existing shortcut: the canvas keys (here Delete) still work while
/// Find, History, Validation, Error History, Spell check or the Interaction Gallery is open.
#[test]
fn m98_m16_existing_delete_key_still_works_behind_tool_windows() {
    type FlagSetter = (&'static str, fn(&mut crate::Editor));
    let setters: [FlagSetter; 6] = [
        ("find.open", |e| e.ui.find.open = true),
        ("show_history", |e| e.ui.show_history = true),
        ("show_validation_window", |e| {
            e.ui.show_validation_window = true
        }),
        ("show_error_history_window", |e| {
            e.ui.show_error_history_window = true
        }),
        ("spell_check.open", |e| e.ui.spell_check.open = true),
        ("show_interaction_gallery", |e| {
            e.ui.show_interaction_gallery = true
        }),
    ];
    for (name, set_open) in setters {
        let mut h = hello_harness();
        let objects = &h.editor.session.course.scenes[0].slides[0].objects;
        let initial_count = objects.len();
        let victim = objects.first().expect("an object").id.clone();
        set_open(&mut h.editor);
        h.editor.selection.set_many([victim.clone()]);
        h.idle_frame();
        h.press(Key::Delete, Modifiers::NONE);
        let after = &h.editor.session.course.scenes[0].slides[0].objects;
        assert_eq!(
            after.len(),
            initial_count - 1,
            "Delete must still delete the selection when {name} is open"
        );
        assert!(after.iter().all(|o| o.id != victim));
    }
}

#[test]
fn m98_m17_valid_hex_draft_commits_when_clicking_another_object() {
    // 1. Shape text Colour field
    let mut course = Course::from_json(include_str!("../../../examples/hello-course/course.json"))
        .expect("hello course");
    course.scenes[0].slides[0].objects[0].kind = serde_json::from_value(json!({
        "type": "shape",
        "shape": "rounded_rectangle",
        "fill": "#FFFFFF",
        "text": {"text": "Hello", "style": {"color": "#315779"}}
    }))
    .expect("shape");
    course.scenes[0].slides[0].objects[0].frame = coursecraft_course::Rect {
        x: 40.0,
        y: 40.0,
        w: 200.0,
        h: 100.0,
    };
    let mut other = course.scenes[0].slides[0].objects[0].clone();
    other.id = "tx".into();
    other.frame = coursecraft_course::Rect {
        x: 400.0,
        y: 300.0,
        w: 200.0,
        h: 100.0,
    };
    other.kind = serde_json::from_value(json!({
        "type": "text",
        "text": "Other",
        "style": {"color": "#1F1F1F"}
    }))
    .expect("text");
    course.scenes[0].slides[0].objects.push(other);

    let mut h = TestHarness::new_with_size(course, (1440.0, 1500.0));
    h.editor.selection.slide = "s-intro".into();
    h.editor.selection.set_many(["title"]);
    h.editor.ui.properties_tab = PropertiesTab::Object;
    h.idle_frame();
    h.idle_frame();

    let field = h
        .find_text_in("#315779", h.right_panel_rect())
        .expect("shape text colour field");
    h.click_at(field);
    h.press(Key::A, Modifiers::COMMAND);
    h.type_text("#12AB34");
    h.idle_frame();
    assert_eq!(h.editor.session.undo_len(), 0);

    let tx_center = slide_to_screen(&mut h, 500.0, 350.0);
    h.frame(vec![egui::Event::PointerMoved(tx_center)]);
    h.frame(vec![egui::Event::PointerButton {
        pos: tx_center,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::default(),
    }]);
    assert_eq!(
        h.editor.ui.last_seen_revision, h.editor.session.revision,
        "revision must be synced on the same frame the pending hex draft commits"
    );
    assert!(
        h.ctx.has_requested_repaint(),
        "flushing a pending hex draft must request a repaint so the canvas updates"
    );
    h.frame(vec![egui::Event::PointerButton {
        pos: tx_center,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::default(),
    }]);
    h.idle_frame();

    assert_eq!(h.editor.selection.object.as_deref(), Some("tx"));
    assert_eq!(h.editor.session.undo_len(), 1);
    let ObjectKind::Shape {
        text: Some(text), ..
    } = &h.editor.session.course.scenes[0].slides[0].objects[0].kind
    else {
        panic!("expected shape with text");
    };
    let saved_color = match text.runs.as_slice() {
        [] => &text.style.color.0,
        [run] => &run.color.as_ref().unwrap_or(&text.style.color).0,
        _ => panic!("expected single run"),
    };
    assert_eq!(saved_color, "#12AB34");

    // 2. Text box Outline colour field
    let mut course2 = Course::from_json(include_str!("../../../examples/hello-course/course.json"))
        .expect("hello course");
    course2.scenes[0].slides[0].objects[0].kind = serde_json::from_value(json!({
        "type": "text",
        "text": "Box",
        "style": {},
        "outline": {"width": 2.0, "color": "#315779"}
    }))
    .expect("text with outline");
    course2.scenes[0].slides[0].objects[0].frame = coursecraft_course::Rect {
        x: 40.0,
        y: 40.0,
        w: 200.0,
        h: 100.0,
    };
    let mut other2 = course2.scenes[0].slides[0].objects[0].clone();
    other2.id = "tx2".into();
    other2.frame = coursecraft_course::Rect {
        x: 400.0,
        y: 300.0,
        w: 200.0,
        h: 100.0,
    };
    other2.kind = serde_json::from_value(json!({
        "type": "text",
        "text": "Other",
        "style": {"color": "#1F1F1F"}
    }))
    .expect("other text");
    course2.scenes[0].slides[0].objects.push(other2);

    let mut h2 = TestHarness::new_with_size(course2, (1440.0, 1500.0));
    h2.editor.selection.slide = "s-intro".into();
    h2.editor.selection.set_many(["title"]);
    h2.editor.ui.properties_tab = PropertiesTab::Object;
    h2.idle_frame();
    h2.idle_frame();

    let outline_field = h2
        .find_text_in("#315779", h2.right_panel_rect())
        .expect("outline colour field");
    h2.click_at(outline_field);
    h2.press(Key::A, Modifiers::COMMAND);
    h2.type_text("#556677");
    h2.idle_frame();

    let tx2_center = slide_to_screen(&mut h2, 500.0, 350.0);
    h2.click_at(tx2_center);
    h2.idle_frame();

    assert_eq!(h2.editor.selection.object.as_deref(), Some("tx2"));
    assert_eq!(h2.editor.session.undo_len(), 1);
    let ObjectKind::Text {
        outline: Some(border),
        ..
    } = &h2.editor.session.course.scenes[0].slides[0].objects[0].kind
    else {
        panic!("expected text with outline");
    };
    assert_eq!(border.color.0, "#556677");
}

#[test]
fn m98_m17_unchecking_outline_cancels_pending_hex_draft() {
    let mut course = Course::from_json(include_str!("../../../examples/hello-course/course.json"))
        .expect("hello course");
    course.scenes[0].slides[0].objects[0].kind = serde_json::from_value(json!({
        "type": "text",
        "text": "Box",
        "style": {},
        "outline": {"width": 2.0, "color": "#315779"}
    }))
    .expect("text with outline");

    let mut h = TestHarness::new_with_size(course, (1440.0, 1500.0));
    h.editor.selection.slide = "s-intro".into();
    h.editor.selection.set_many(["title"]);
    h.editor.ui.properties_tab = PropertiesTab::Object;
    h.idle_frame();
    h.idle_frame();

    let right = h.right_panel_rect();
    let outline_label = h.find_text_in("Outline", right).expect("outline row label");
    let checkbox = h
        .last_widgets
        .iter()
        .find(|w| {
            w.role == egui::accesskit::Role::CheckBox
                && right.contains(w.bounds.center())
                && (w.bounds.center().y - outline_label.y).abs() < 14.0
        })
        .map(|w| w.bounds.center())
        .expect("outline checkbox");

    let outline_field = h
        .find_text_in("#315779", right)
        .expect("outline colour field");
    h.click_at(outline_field);
    h.press(Key::A, Modifiers::COMMAND);
    h.type_text("#556677");
    h.idle_frame();
    assert_eq!(h.editor.session.undo_len(), 0);

    // Single-frame tap-to-click toggling the Outline checkbox off must not let
    // the stale pending hex draft re-enable the outline.
    h.frame(vec![
        egui::Event::PointerMoved(checkbox),
        egui::Event::PointerButton {
            pos: checkbox,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::default(),
        },
        egui::Event::PointerButton {
            pos: checkbox,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::default(),
        },
    ]);
    h.idle_frame();

    let ObjectKind::Text { outline, .. } =
        &h.editor.session.course.scenes[0].slides[0].objects[0].kind
    else {
        panic!("expected text object");
    };
    assert!(
        outline.is_none(),
        "unchecking Outline must not be undone by a pending colour draft: {outline:?}"
    );
    assert_eq!(h.editor.session.undo_len(), 1);
}

#[test]
fn m98_m17_edit_state_mode_valid_hex_draft_commits_to_state() {
    let mut course = Course::from_json(include_str!("../../../examples/hello-course/course.json"))
        .expect("hello course");
    course.scenes[0].slides[0].objects[0].kind = serde_json::from_value(json!({
        "type": "shape",
        "shape": "rounded_rectangle",
        "fill": "#FFFFFF",
        "text": {"text": "Hello", "style": {"color": "#315779"}}
    }))
    .expect("shape");
    course.scenes[0].slides[0].objects[0].states = vec![coursecraft_course::StateDef {
        name: "hover".into(),
        ..Default::default()
    }];

    let mut h = TestHarness::new_with_size(course, (1440.0, 1500.0));
    h.editor.selection.slide = "s-intro".into();
    h.editor.enter_edit_state("s-intro", "title", "hover");
    h.editor.ui.properties_tab = PropertiesTab::Object;
    h.idle_frame();
    h.idle_frame();

    let field = h
        .find_text_in("#315779", h.right_panel_rect())
        .expect("shape text colour field in Edit-State Mode");
    h.click_at(field);
    h.press(Key::A, Modifiers::COMMAND);
    h.type_text("#12AB34");
    h.idle_frame();
    assert_eq!(h.editor.session.undo_len(), 0);

    // Leaving Edit-State Mode / switching inspector tab flushes the routed
    // state patch on that frame.
    h.editor.exit_edit_state();
    h.idle_frame();
    assert_eq!(
        h.editor.ui.last_seen_revision, h.editor.session.revision,
        "revision must stay in sync after flushing an Edit-State Mode hex draft"
    );
    assert!(
        h.ctx.has_requested_repaint(),
        "flushing an Edit-State Mode hex draft must request a repaint"
    );
    h.idle_frame();

    assert_eq!(h.editor.session.undo_len(), 1);
    let obj = &h.editor.session.course.scenes[0].slides[0].objects[0];
    let ObjectKind::Shape {
        text: Some(normal_text),
        ..
    } = &obj.kind
    else {
        panic!("expected shape with text");
    };
    let normal_color = match normal_text.runs.as_slice() {
        [] => &normal_text.style.color.0,
        [run] => &run.color.as_ref().unwrap_or(&normal_text.style.color).0,
        _ => panic!("expected single run"),
    };
    assert_eq!(
        normal_color, "#315779",
        "Normal state text colour must remain unchanged"
    );
    let hover = obj
        .states
        .iter()
        .find(|s| s.name == "hover")
        .expect("hover state");
    let hover_color = hover
        .runs
        .as_deref()
        .and_then(|runs| runs.first())
        .and_then(|run| run.color.as_ref())
        .or_else(|| hover.text_style.as_ref().map(|s| &s.color))
        .map(|c| c.0.as_str());
    assert_eq!(
        hover_color,
        Some("#12AB34"),
        "hover state must receive the pending hex draft colour"
    );
}

#[test]
fn m98_l8_empty_shape_hex_sets_text_colour() {
    let mut course = Course::from_json(include_str!("../../../examples/hello-course/course.json"))
        .expect("hello course");
    course.scenes[0].slides[0].objects[0].kind = serde_json::from_value(json!({
        "type": "shape",
        "shape": "rounded_rectangle",
        "fill": "#FFFFFF"
    }))
    .expect("empty shape");

    let mut h = TestHarness::new_with_size(course, (1440.0, 1500.0));
    h.editor.selection.slide = "s-intro".into();
    h.editor.selection.set_many(["title"]);
    h.editor.ui.properties_tab = PropertiesTab::Object;
    h.idle_frame();
    h.idle_frame();

    let field = h
        .find_text_in("#1F1F1F", h.right_panel_rect())
        .expect("shape text colour field");
    h.type_field_then_enter(field, "#12AB34");

    let ObjectKind::Shape {
        text: Some(text), ..
    } = &h.editor.session.course.scenes[0].slides[0].objects[0].kind
    else {
        panic!("expected shape with text");
    };
    assert_eq!(text.style.color.0, "#12AB34");
    assert_eq!(h.editor.session.undo_len(), 1);
}

#[test]
fn m98_l9_ctrl_t_in_edit_state_mode_starts_typing() {
    let mut course = Course::from_json(include_str!("../../../examples/hello-course/course.json"))
        .expect("hello course");
    course.scenes[0].slides[0].objects[0].kind = serde_json::from_value(json!({
        "type": "shape",
        "shape": "rounded_rectangle",
        "fill": "#FFFFFF"
    }))
    .expect("shape");
    course.scenes[0].slides[0].objects[0].states = vec![coursecraft_course::StateDef {
        name: "hover".into(),
        ..Default::default()
    }];

    let mut h = TestHarness::new_with_size(course, (1440.0, 1500.0));
    h.editor.selection.slide = "s-intro".into();
    h.editor.enter_edit_state("s-intro", "title", "hover");
    h.idle_frame();
    h.idle_frame();

    h.press(Key::T, Modifiers::COMMAND);
    assert!(
        h.editor.ui.inline_edit.is_some(),
        "Cmd+T in Edit-State Mode should start typing in the new extra text"
    );
}

#[test]
fn m98_l10_ctrl_shift_t_and_j_do_not_trigger_ctrl_t_j() {
    let mut h = hello_harness();
    let initial_count = h.editor.session.course.scenes[0].slides[0].objects.len();

    h.press(Key::T, Modifiers::COMMAND | Modifiers::SHIFT);
    h.press(Key::T, Modifiers::COMMAND | Modifiers::ALT);
    assert_eq!(
        h.editor.session.course.scenes[0].slides[0].objects.len(),
        initial_count
    );

    let reqs_shift = press_key(&mut h, Key::J, Modifiers::COMMAND | Modifiers::SHIFT);
    assert!(
        !reqs_shift
            .iter()
            .any(|r| matches!(r, EditorRequest::PickImage))
    );

    let reqs_alt = press_key(&mut h, Key::J, Modifiers::COMMAND | Modifiers::ALT);
    assert!(
        !reqs_alt
            .iter()
            .any(|r| matches!(r, EditorRequest::PickImage))
    );
}
