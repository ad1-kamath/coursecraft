//! M97 T1: dialog layer focus trap, chrome disabling, Escape and access tree.

use coursecraft_course::Course;
use coursecraft_logic::{Input, Player};
use egui::{Event, Key, Modifiers, Pos2, RawInput, Rect, Vec2, pos2, vec2};
use serde_json::{Value, json};

use crate::access::{AccessRole, build_access_tree, dom_element_id, dom_parent_key};
use crate::compose::compose;
use crate::focus::{ChromeButton, ExternalFocus, FocusManager, FocusTarget};
use crate::player_frame::{FrameOutput, PlayerFrame};
use crate::view::SlideView;

fn course(slides: Value) -> Course {
    let raw = json!({
        "schema_version": 1,
        "id": "m97-t1-focus-access",
        "title": "M97 T1 Focus Access",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{ "id": "sc", "title": "Scene", "slides": slides }]
    });
    Course::from_json(&raw.to_string()).expect("valid course")
}

fn started(course: &Course) -> Player<'_> {
    let mut player = Player::new(course).expect("player");
    player.handle(&Input::Start);
    player
}

fn button(id: &str, x: f64, y: f64) -> Value {
    json!({
        "id": id,
        "kind": { "type": "button", "label": id },
        "frame": { "x": x, "y": y, "w": 100.0, "h": 40.0 }
    })
}

fn text(id: &str, label: &str, x: f64, y: f64) -> Value {
    json!({
        "id": id,
        "kind": { "type": "text", "text": label },
        "frame": { "x": x, "y": y, "w": 240.0, "h": 40.0 }
    })
}

fn show_on_start(layer: &str) -> Value {
    json!({
        "when": { "event": "timeline_starts" },
        "action": { "action": "show_layer", "layer": layer }
    })
}

fn click_shows(object: &str, layer: &str) -> Value {
    json!({
        "when": { "event": "click", "object": object },
        "action": { "action": "show_layer", "layer": layer }
    })
}

fn key_event(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

fn focus_update(
    ctx: &egui::Context,
    focus: &mut FocusManager,
    player: &Player<'_>,
    events: Vec<Event>,
) -> Vec<Input> {
    let raw = RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 450.0))),
        events,
        ..Default::default()
    };
    let mut inputs = Vec::new();
    let mut drawer = false;
    let full = ctx.run_ui(raw, |ui| {
        inputs = focus.update(ui, player, true, false, &mut drawer, None);
    });
    full.drop_without_applying_deltas();
    inputs
}

fn focus_on(
    ctx: &egui::Context,
    focus: &mut FocusManager,
    player: &Player<'_>,
    target: FocusTarget,
) {
    focus.external(ExternalFocus::Focused(target));
    let _ = focus_update(ctx, focus, player, Vec::new());
}

fn dialog_button_course() -> Course {
    course(json!([{
        "id": "s1",
        "title": "One",
        "duration_ms": 10000,
        "objects": [
            button("base_first", 20.0, 20.0),
            button("base_btn", 20.0, 80.0),
            button("base_other", 20.0, 140.0)
        ],
        "layers": [{
            "id": "dlg",
            "name": "Dialog",
            "presentation": "dialog",
            "hide_other_layers": false,
            "objects": [
                button("dlg_a", 400.0, 20.0),
                button("dlg_b", 400.0, 80.0)
            ]
        }],
        "triggers": [click_shows("base_btn", "dlg")]
    }]))
}

#[test]
fn m100_s15d_retry_returns_keyboard_focus_to_submit() {
    let mut c = course(json!([]));
    let mut slide = coursecraft_course::scaffold::question_slide(
        &c.theme,
        c.slide_size,
        "quiz".into(),
        coursecraft_course::QuestionKind::MultipleChoice,
        "Question".into(),
        &|q| q.attempts = 2,
    )
    .unwrap();
    coursecraft_course::scaffold::add_try_again_layer(&mut slide, &c.theme, c.slide_size);
    c.scenes[0].slides.push(slide);
    let mut p = started(&c);
    let ctx = egui::Context::default();
    let mut focus = FocusManager::new();
    p.handle(&Input::SelectChoice { choice: "b".into() });
    let submit = FocusTarget::Object("button1".into());
    focus_on(&ctx, &mut focus, &p, submit.clone());
    p.handle(&Input::Click {
        object: "button1".into(),
    });
    let _ = focus_update(&ctx, &mut focus, &p, Vec::new());
    let retry = p.active_dialog_layer().unwrap().objects[4].id.clone();
    assert_eq!(focus.focused(), Some(&FocusTarget::Object(retry.clone())));
    p.handle(&Input::Click { object: retry });
    let _ = focus_update(&ctx, &mut focus, &p, Vec::new());
    assert_eq!(focus.focused(), Some(&submit));
}

#[test]
fn m97_t1_focus_moves_into_dialog_traps_tab_and_returns_on_close() {
    let course = dialog_button_course();
    let mut player = started(&course);
    let ctx = egui::Context::default();
    let mut focus = FocusManager::new();
    focus_on(
        &ctx,
        &mut focus,
        &player,
        FocusTarget::Object("base_btn".into()),
    );
    assert_eq!(
        focus.focused(),
        Some(&FocusTarget::Object("base_btn".into()))
    );

    player.handle(&Input::Click {
        object: "base_btn".into(),
    });
    let _ = focus_update(&ctx, &mut focus, &player, Vec::new());
    assert_eq!(player.active_dialog_layer_id(), Some("dlg"));
    assert_eq!(focus.focused(), Some(&FocusTarget::Object("dlg_a".into())));
    assert_eq!(
        focus.list(),
        &[
            FocusTarget::Object("dlg_a".into()),
            FocusTarget::Object("dlg_b".into())
        ]
    );

    let _ = focus_update(
        &ctx,
        &mut focus,
        &player,
        vec![key_event(Key::Tab, Modifiers::NONE)],
    );
    assert_eq!(focus.focused(), Some(&FocusTarget::Object("dlg_b".into())));
    let _ = focus_update(
        &ctx,
        &mut focus,
        &player,
        vec![key_event(Key::Tab, Modifiers::NONE)],
    );
    assert_eq!(
        focus.focused(),
        Some(&FocusTarget::Object("dlg_a".into())),
        "Tab wraps inside the dialog"
    );
    let _ = focus_update(
        &ctx,
        &mut focus,
        &player,
        vec![key_event(Key::Tab, Modifiers::SHIFT)],
    );
    assert_eq!(
        focus.focused(),
        Some(&FocusTarget::Object("dlg_b".into())),
        "Shift+Tab wraps inside the dialog"
    );

    player.handle(&Input::KeyPressed {
        key: "escape".into(),
    });
    let _ = focus_update(&ctx, &mut focus, &player, Vec::new());
    assert_eq!(player.active_dialog_layer_id(), None);
    assert_eq!(
        focus.focused(),
        Some(&FocusTarget::Object("base_btn".into())),
        "focus returns to the base button that opened the dialog"
    );
}

#[test]
fn m97_t1_empty_dialog_focuses_layer_container_and_closes_on_esc() {
    let course = course(json!([{
        "id": "s1",
        "title": "One",
        "duration_ms": 10000,
        "objects": [button("base_btn", 20.0, 20.0)],
        "layers": [{
            "id": "dlg",
            "name": "Dialog",
            "presentation": "dialog",
            "hide_other_layers": false,
            "objects": [text("dlg_text", "Only text", 400.0, 20.0)]
        }],
        "triggers": [click_shows("base_btn", "dlg")]
    }]));
    let mut player = started(&course);
    let ctx = egui::Context::default();
    let mut focus = FocusManager::new();
    focus_on(
        &ctx,
        &mut focus,
        &player,
        FocusTarget::Object("base_btn".into()),
    );
    player.handle(&Input::Click {
        object: "base_btn".into(),
    });
    let _ = focus_update(&ctx, &mut focus, &player, Vec::new());
    let dialog_target = FocusTarget::DialogLayer("dlg".into());
    assert_eq!(focus.focused(), Some(&dialog_target));
    assert_eq!(focus.list(), std::slice::from_ref(&dialog_target));

    let _ = focus_update(
        &ctx,
        &mut focus,
        &player,
        vec![key_event(Key::Tab, Modifiers::NONE)],
    );
    assert_eq!(focus.focused(), Some(&dialog_target));
    let _ = focus_update(
        &ctx,
        &mut focus,
        &player,
        vec![key_event(Key::Tab, Modifiers::SHIFT)],
    );
    assert_eq!(focus.focused(), Some(&dialog_target));

    let mut harness = Harness::new(1280.0, 720.0);
    for _ in 0..2 {
        let _ = harness.run(&player, Vec::new());
    }
    let output = harness.run(&player, vec![key_event(Key::Escape, Modifiers::NONE)]);
    assert!(
        output.inputs.contains(&Input::KeyPressed {
            key: "escape".into()
        }),
        "Escape emits the dialog close input: {:?}",
        output.inputs
    );
    for input in &output.inputs {
        player.handle(input);
    }
    assert_eq!(player.active_dialog_layer_id(), None);
    assert!(
        !player.dialog_layer_open(),
        "Escape closed the dialog layer"
    );
}

#[test]
fn m97_t1_stacked_dialogs_focus_handoff_and_return() {
    let course = course(json!([{
        "id": "s1",
        "title": "One",
        "duration_ms": 10000,
        "objects": [
            button("base_first", 20.0, 20.0),
            button("base_btn", 20.0, 80.0)
        ],
        "layers": [
            {
                "id": "dlg1",
                "name": "First dialog",
                "presentation": "dialog",
                "hide_other_layers": false,
                "objects": [
                    button("d1_first", 400.0, 20.0),
                    button("d1_btn", 400.0, 80.0)
                ]
            },
            {
                "id": "dlg2",
                "name": "Second dialog",
                "presentation": "dialog",
                "hide_other_layers": false,
                "objects": [button("d2_btn", 600.0, 20.0)]
            }
        ],
        "triggers": [
            click_shows("base_btn", "dlg1"),
            click_shows("d1_btn", "dlg2")
        ]
    }]));
    let mut player = started(&course);
    let ctx = egui::Context::default();
    let mut focus = FocusManager::new();
    focus_on(
        &ctx,
        &mut focus,
        &player,
        FocusTarget::Object("base_btn".into()),
    );

    player.handle(&Input::Click {
        object: "base_btn".into(),
    });
    let _ = focus_update(&ctx, &mut focus, &player, Vec::new());
    assert_eq!(player.active_dialog_layer_id(), Some("dlg1"));
    assert_eq!(
        focus.focused(),
        Some(&FocusTarget::Object("d1_first".into()))
    );

    focus_on(
        &ctx,
        &mut focus,
        &player,
        FocusTarget::Object("d1_btn".into()),
    );
    player.handle(&Input::Click {
        object: "d1_btn".into(),
    });
    let _ = focus_update(&ctx, &mut focus, &player, Vec::new());
    assert_eq!(player.active_dialog_layer_id(), Some("dlg2"));
    assert_eq!(
        focus.focused(),
        Some(&FocusTarget::Object("d2_btn".into())),
        "focus moves to the stacked dialog"
    );
    assert_eq!(focus.list(), &[FocusTarget::Object("d2_btn".into())]);

    player.handle(&Input::KeyPressed {
        key: "escape".into(),
    });
    let _ = focus_update(&ctx, &mut focus, &player, Vec::new());
    assert_eq!(player.active_dialog_layer_id(), Some("dlg1"));
    assert_eq!(
        focus.focused(),
        Some(&FocusTarget::Object("d1_btn".into())),
        "closing the top dialog returns focus to the dialog below"
    );

    player.handle(&Input::KeyPressed {
        key: "escape".into(),
    });
    let _ = focus_update(&ctx, &mut focus, &player, Vec::new());
    assert_eq!(player.active_dialog_layer_id(), None);
    assert_eq!(
        focus.focused(),
        Some(&FocusTarget::Object("base_btn".into())),
        "closing the last dialog returns focus to the base opener"
    );
}

struct Harness {
    ctx: egui::Context,
    frame: PlayerFrame,
    view: SlideView,
    size: Vec2,
    time: f64,
}

impl Harness {
    fn new(width: f32, height: f32) -> Self {
        let ctx = egui::Context::default();
        crate::install_fonts(&ctx);
        Self {
            ctx,
            frame: PlayerFrame::new(),
            view: SlideView::new(),
            size: vec2(width, height),
            time: 0.0,
        }
    }

    fn run(&mut self, player: &Player<'_>, events: Vec<Event>) -> FrameOutput {
        self.time += 0.1;
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), self.size)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let mut output = FrameOutput::default();
        let frame = &mut self.frame;
        let view = &mut self.view;
        let full = self.ctx.run_ui(raw, |ui| {
            output = frame.show(ui, player, view, None);
        });
        full.drop_without_applying_deltas();
        output
    }
}

fn click(pos: Pos2) -> Vec<Event> {
    vec![
        Event::PointerMoved(pos),
        Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        },
        Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        },
    ]
}

fn chrome_course() -> Course {
    course(json!([
        {
            "id": "s1",
            "title": "One",
            "duration_ms": 10000,
            "objects": []
        },
        {
            "id": "s2",
            "title": "Two",
            "duration_ms": 10000,
            "objects": [{
                "id": "audio1",
                "name": "Audio",
                "kind": {
                    "type": "audio",
                    "src": "a.wav",
                    "autoplay": false,
                    "captions": "a.vtt"
                },
                "frame": { "x": 0.0, "y": 0.0, "w": 48.0, "h": 48.0 }
            }],
            "layers": [{
                "id": "dlg",
                "name": "Dialog",
                "presentation": "dialog",
                "hide_other_layers": false,
                "objects": [text("dlg_text", "Modal content", 400.0, 100.0)]
            }],
            "triggers": [show_on_start("dlg")]
        },
        {
            "id": "s3",
            "title": "Three",
            "duration_ms": 10000,
            "objects": []
        }
    ]))
}

fn assert_chrome_controls_disabled(harness: &mut Harness, player: &Player<'_>) {
    for button in [
        ChromeButton::Previous,
        ChromeButton::Next,
        ChromeButton::PlayPause,
        ChromeButton::Seek,
        ChromeButton::Outline,
        ChromeButton::Captions,
        ChromeButton::Speed,
        ChromeButton::Mute,
        ChromeButton::Volume,
    ] {
        let rect = harness
            .frame
            .chrome_rect(&button)
            .unwrap_or_else(|| panic!("missing chrome button {button:?}"))
            .center();
        let output = harness.run(player, click(rect));
        assert!(
            output.inputs.is_empty(),
            "{button:?} must emit no inputs while a dialog is open: {:?}",
            output.inputs
        );
        assert!(!harness.frame.drawer_open());
        assert!(!harness.frame.captions_on());
        assert!(!harness.frame.caption_menu_open());
    }
}

fn assert_chrome_shortcuts_disabled(harness: &mut Harness, player: &Player<'_>) {
    for (name, key) in [
        ("M", Key::M),
        ("C", Key::C),
        ("Space", Key::Space),
        ("ArrowLeft", Key::ArrowLeft),
        ("ArrowRight", Key::ArrowRight),
    ] {
        let output = harness.run(player, vec![key_event(key, Modifiers::NONE)]);
        assert!(
            output.inputs.is_empty(),
            "{name} must be ignored while a dialog is open: {:?}",
            output.inputs
        );
        assert!(!harness.frame.drawer_open(), "{name} opened the drawer");
        assert!(!harness.frame.captions_on(), "{name} toggled captions");
        assert!(
            !harness.frame.caption_menu_open(),
            "{name} opened the caption menu"
        );
    }
}

fn chrome_center(harness: &Harness, button: &ChromeButton) -> Pos2 {
    harness
        .frame
        .chrome_rect(button)
        .unwrap_or_else(|| panic!("missing chrome button {button:?}"))
        .center()
}

fn assert_chrome_works_after_close(harness: &mut Harness, player: &Player<'_>) {
    let next = chrome_center(harness, &ChromeButton::Next);
    let output = harness.run(player, click(next));
    assert!(
        output.inputs.contains(&Input::Next),
        "Next works again after the dialog closes: {:?}",
        output.inputs
    );
    let previous = chrome_center(harness, &ChromeButton::Previous);
    let output = harness.run(player, click(previous));
    assert!(
        output.inputs.contains(&Input::Previous),
        "Previous works again after the dialog closes: {:?}",
        output.inputs
    );
    let play = chrome_center(harness, &ChromeButton::PlayPause);
    let output = harness.run(player, click(play));
    assert!(
        output.inputs.iter().any(|input| matches!(
            input,
            Input::PlayerPause | Input::PlayerResume | Input::PlayerSeek { .. }
        )),
        "Play/Pause works again: {:?}",
        output.inputs
    );
    let seek = chrome_center(harness, &ChromeButton::Seek);
    let output = harness.run(player, click(seek));
    assert!(
        output
            .inputs
            .iter()
            .any(|input| matches!(input, Input::PlayerSeek { .. })),
        "Seek works again: {:?}",
        output.inputs
    );
    let captions = chrome_center(harness, &ChromeButton::Captions);
    let _ = harness.run(player, click(captions));
    assert!(harness.frame.captions_on(), "captions click works again");
    let _ = harness.run(player, click(captions));
    assert!(!harness.frame.captions_on());

    let speed = chrome_center(harness, &ChromeButton::Speed);
    let _ = harness.run(player, click(speed));
    let _ = harness.run(player, Vec::new());
    let top = pos2(speed.x, speed.y - 24.0 - 5.0 * 30.0 - 12.0);
    let output = harness.run(player, click(top));
    assert!(
        output
            .inputs
            .iter()
            .any(|input| matches!(input, Input::SetSpeed { .. })),
        "speed menu works again: {:?}",
        output.inputs
    );

    let output = harness.run(player, vec![key_event(Key::M, Modifiers::NONE)]);
    assert!(output.inputs.is_empty());
    assert!(harness.frame.drawer_open(), "M opens the drawer again");
    let _ = harness.run(player, vec![key_event(Key::Escape, Modifiers::NONE)]);
    assert!(!harness.frame.drawer_open());

    let output = harness.run(player, vec![key_event(Key::C, Modifiers::NONE)]);
    assert!(output.inputs.is_empty());
    assert!(harness.frame.captions_on(), "C toggles captions again");
    let output = harness.run(player, vec![key_event(Key::ArrowRight, Modifiers::NONE)]);
    assert!(
        output.inputs.contains(&Input::Next),
        "ArrowRight navigates again: {:?}",
        output.inputs
    );
    let output = harness.run(player, vec![key_event(Key::ArrowLeft, Modifiers::NONE)]);
    assert!(
        output.inputs.contains(&Input::Previous),
        "ArrowLeft navigates again: {:?}",
        output.inputs
    );
    let output = harness.run(player, vec![key_event(Key::Space, Modifiers::NONE)]);
    assert!(
        output.inputs.iter().any(|input| matches!(
            input,
            Input::PlayerPause | Input::PlayerResume | Input::PlayerSeek { .. }
        )),
        "Space plays or pauses again: {:?}",
        output.inputs
    );
}

#[test]
fn m97_t1_chrome_controls_and_shortcuts_disabled_while_dialog_open() {
    let course = chrome_course();
    let mut player = started(&course);
    player.handle(&Input::Next);
    assert_eq!(player.current_slide().map(|s| s.id.as_str()), Some("s2"));
    assert!(player.dialog_layer_open());

    let mut harness = Harness::new(1280.0, 720.0);
    harness.frame.can_speed = true;
    for _ in 0..2 {
        let _ = harness.run(&player, Vec::new());
    }
    assert!(player.dialog_layer_open());

    assert_chrome_controls_disabled(&mut harness, &player);
    assert_chrome_shortcuts_disabled(&mut harness, &player);

    let output = harness.run(&player, vec![key_event(Key::Escape, Modifiers::NONE)]);
    assert!(output.inputs.contains(&Input::KeyPressed {
        key: "escape".into()
    }));
    for input in &output.inputs {
        player.handle(input);
    }
    assert!(!player.dialog_layer_open());
    let _ = harness.run(&player, Vec::new());

    assert_chrome_works_after_close(&mut harness, &player);
}

fn access_tree_for(player: &Player<'_>) -> crate::access::AccessTree {
    let mut frame = PlayerFrame::new();
    let drawer = frame.drawer_open();
    frame.focus_mut().rebuild(player, false, false, drawer);
    let items = compose(player);
    build_access_tree(player, &frame, &items, false, false)
}

#[test]
fn m97_t1_access_tree_dialog_labelledby_describedby_and_exclusion() {
    let course = course(json!([{
        "id": "s1",
        "title": "Slide",
        "duration_ms": 10000,
        "objects": [
            button("open", 20.0, 20.0),
            text("base_text", "Base text", 20.0, 100.0)
        ],
        "layers": [
            {
                "id": "other",
                "name": "Other",
                "hide_other_layers": false,
                "objects": [text("other_text", "Other layer text", 200.0, 100.0)]
            },
            {
                "id": "dlg",
                "name": "Confirm action",
                "presentation": "dialog",
                "hide_other_layers": false,
                "dialog_label": "title_obj",
                "dialog_description": "desc_obj",
                "objects": [
                    text("title_obj", "Are you sure?", 400.0, 20.0),
                    text("desc_obj", "This cannot be undone.", 400.0, 80.0),
                    button("dlg_btn", 400.0, 160.0)
                ]
            }
        ],
        "triggers": [
            show_on_start("other"),
            click_shows("open", "dlg")
        ]
    }]));
    let mut player = started(&course);
    player.handle(&Input::Click {
        object: "open".into(),
    });
    assert_eq!(player.active_dialog_layer_id(), Some("dlg"));
    let tree = access_tree_for(&player);

    let dialog = tree
        .nodes
        .iter()
        .find(|node| node.role == AccessRole::Dialog)
        .expect("dialog node");
    assert_eq!(dialog.key, "dialog:layer:s1:dlg");
    assert_eq!(dialog.label, "Confirm action");
    assert_eq!(dom_parent_key(&tree, dialog), None);

    let title = tree
        .nodes
        .iter()
        .find(|node| node.label == "Are you sure?")
        .expect("title node");
    let description = tree
        .nodes
        .iter()
        .find(|node| node.label == "This cannot be undone.")
        .expect("description node");
    assert_eq!(dialog.labelled_by, dom_element_id(&title.key));
    assert_eq!(dialog.described_by, dom_element_id(&description.key));
    assert!(
        dialog.labelled_by.is_some(),
        "same-layer title has a DOM id to point at"
    );
    assert!(
        dialog.described_by.is_some(),
        "same-layer description has a DOM id to point at"
    );

    let child_button = tree
        .nodes
        .iter()
        .find(|node| node.target == Some(FocusTarget::Object("dlg_btn".into())))
        .expect("dialog button node");
    for child in [title, description, child_button] {
        assert_eq!(
            dom_parent_key(&tree, child),
            Some(dialog.key.as_str()),
            "dialog child must nest under the dialog container"
        );
    }

    assert!(
        !tree
            .nodes
            .iter()
            .any(|node| node.label.contains("Base text")),
        "base content is excluded from the modal dialog tree"
    );
    assert!(
        !tree
            .nodes
            .iter()
            .any(|node| node.label.contains("Other layer text")),
        "other visible layers are excluded from the modal dialog tree"
    );
    assert!(
        !tree
            .nodes
            .iter()
            .any(|node| node.key.starts_with("chrome:")),
        "chrome nodes are excluded from the modal dialog tree"
    );
}

#[test]
fn m97_t1_access_tree_invalid_dialog_ids_fall_back_to_layer_name() {
    let course = course(json!([{
        "id": "s1",
        "title": "Slide",
        "duration_ms": 10000,
        "objects": [
            button("open", 20.0, 20.0),
            text("base_text", "Base text", 20.0, 100.0)
        ],
        "layers": [{
            "id": "dlg",
            "name": "Delete item",
            "presentation": "dialog",
            "hide_other_layers": false,
            "dialog_label": "base_text",
            "dialog_description": "missing_object",
            "objects": [text("dlg_text", "Dialog body", 400.0, 20.0)]
        }],
        "triggers": [click_shows("open", "dlg")]
    }]));
    let mut player = started(&course);
    player.handle(&Input::Click {
        object: "open".into(),
    });
    let tree = access_tree_for(&player);
    let dialog = tree
        .nodes
        .iter()
        .find(|node| node.role == AccessRole::Dialog)
        .expect("dialog node");
    assert_eq!(dialog.label, "Delete item");
    assert_eq!(dialog.labelled_by, None);
    assert_eq!(dialog.described_by, None);
    assert_eq!(dialog.key, "dialog:layer:s1:dlg");
}

fn apply_inputs(player: &mut Player<'_>, inputs: &[Input]) {
    for input in inputs {
        player.handle(input);
    }
}

#[test]
fn m97_t1_stacked_dialogs_pointer_and_keyboard_return_to_non_first_openers() {
    let course = course(json!([{
        "id": "s1",
        "title": "One",
        "duration_ms": 10000,
        "objects": [
            button("base_first", 40.0, 40.0),
            button("open_dlg1", 40.0, 140.0)
        ],
        "layers": [
            {
                "id": "dlg1",
                "name": "First dialog",
                "presentation": "dialog",
                "hide_other_layers": false,
                "objects": [
                    button("d1_first", 360.0, 40.0),
                    button("open_dlg2", 360.0, 140.0)
                ]
            },
            {
                "id": "dlg2",
                "name": "Second dialog",
                "presentation": "dialog",
                "hide_other_layers": false,
                "objects": [button("d2_btn", 640.0, 40.0)]
            }
        ],
        "triggers": [
            click_shows("open_dlg1", "dlg1"),
            click_shows("open_dlg2", "dlg2")
        ]
    }]));
    let mut player = started(&course);
    let mut harness = Harness::new(1280.0, 720.0);
    for _ in 0..2 {
        let out = harness.run(&player, Vec::new());
        apply_inputs(&mut player, &out.inputs);
    }
    let t = harness.view.last_transform().expect("transform");

    // 1. Pointer-click open_dlg1 -> dlg1 -> pointer-click open_dlg2 -> dlg2.
    let out = harness.run(&player, click(t.to_screen_pos(pos2(90.0, 160.0))));
    apply_inputs(&mut player, &out.inputs);
    assert_eq!(player.active_dialog_layer_id(), Some("dlg1"));
    let out = harness.run(&player, Vec::new());
    apply_inputs(&mut player, &out.inputs);
    assert_eq!(
        harness.frame.focus().focused(),
        Some(&FocusTarget::Object("d1_first".into()))
    );

    let out = harness.run(&player, click(t.to_screen_pos(pos2(410.0, 160.0))));
    apply_inputs(&mut player, &out.inputs);
    assert_eq!(player.active_dialog_layer_id(), Some("dlg2"));
    let out = harness.run(&player, Vec::new());
    apply_inputs(&mut player, &out.inputs);
    assert_eq!(
        harness.frame.focus().focused(),
        Some(&FocusTarget::Object("d2_btn".into()))
    );

    // Escape closes dlg2 and returns focus to open_dlg2 (not d1_first),
    // without overwriting dlg1's saved base opener.
    let out = harness.run(&player, vec![key_event(Key::Escape, Modifiers::NONE)]);
    apply_inputs(&mut player, &out.inputs);
    assert_eq!(player.active_dialog_layer_id(), Some("dlg1"));
    let out = harness.run(&player, Vec::new());
    apply_inputs(&mut player, &out.inputs);
    assert_eq!(
        harness.frame.focus().focused(),
        Some(&FocusTarget::Object("open_dlg2".into())),
        "closing dlg2 returns focus to open_dlg2"
    );

    // Second Escape closes dlg1 and returns focus to open_dlg1 (not base_first).
    let out = harness.run(&player, vec![key_event(Key::Escape, Modifiers::NONE)]);
    apply_inputs(&mut player, &out.inputs);
    assert_eq!(player.active_dialog_layer_id(), None);
    let out = harness.run(&player, Vec::new());
    apply_inputs(&mut player, &out.inputs);
    assert_eq!(
        harness.frame.focus().focused(),
        Some(&FocusTarget::Object("open_dlg1".into())),
        "closing dlg1 returns focus to open_dlg1"
    );

    // 2. Pointer-click base_first, then Tab to open_dlg1 and press Enter to open dlg1.
    let out = harness.run(&player, click(t.to_screen_pos(pos2(90.0, 60.0))));
    apply_inputs(&mut player, &out.inputs);
    assert_eq!(harness.view.last_clicked_object(), Some("base_first"));
    // First Tab reveals the ring on open_dlg1 (already focused), or step until open_dlg1.
    let _ = harness.run(&player, vec![key_event(Key::Tab, Modifiers::NONE)]);
    for _ in 0..8 {
        if harness.frame.focus().focused() == Some(&FocusTarget::Object("open_dlg1".into())) {
            break;
        }
        let _ = harness.run(&player, vec![key_event(Key::Tab, Modifiers::NONE)]);
    }
    assert!(harness.frame.focus().keyboard_mode());
    assert_eq!(
        harness.frame.focus().focused(),
        Some(&FocusTarget::Object("open_dlg1".into()))
    );

    let out = harness.run(&player, vec![key_event(Key::Enter, Modifiers::NONE)]);
    apply_inputs(&mut player, &out.inputs);
    assert_eq!(player.active_dialog_layer_id(), Some("dlg1"));
    let out = harness.run(&player, Vec::new());
    apply_inputs(&mut player, &out.inputs);
    assert_eq!(
        harness.frame.focus().focused(),
        Some(&FocusTarget::Object("d1_first".into()))
    );

    let out = harness.run(&player, vec![key_event(Key::Escape, Modifiers::NONE)]);
    apply_inputs(&mut player, &out.inputs);
    assert_eq!(player.active_dialog_layer_id(), None);
    let out = harness.run(&player, Vec::new());
    apply_inputs(&mut player, &out.inputs);
    assert_eq!(
        harness.frame.focus().focused(),
        Some(&FocusTarget::Object("open_dlg1".into())),
        "keyboard-opened dialog returns to open_dlg1, not stale pointer click base_first"
    );
}

#[test]
fn m97_t1_lightbox_close_disabled_while_dialog_layer_open() {
    let course = course(json!([
        {
            "id": "s1",
            "title": "Main",
            "duration_ms": 10000,
            "objects": [button("open_lb", 40.0, 40.0)],
            "triggers": [{
                "when": { "event": "click", "object": "open_lb" },
                "action": { "action": "lightbox_slide", "slide": "lb" }
            }]
        },
        {
            "id": "lb",
            "title": "Lightbox",
            "duration_ms": 10000,
            "objects": [button("lb_btn", 40.0, 40.0)],
            "layers": [{
                "id": "lb_dlg",
                "name": "Lightbox dialog",
                "presentation": "dialog",
                "hide_other_layers": false,
                "objects": [button("lb_dlg_btn", 240.0, 40.0)]
            }],
            "triggers": [show_on_start("lb_dlg")]
        }
    ]));
    let mut player = started(&course);
    player.handle(&Input::Click {
        object: "open_lb".into(),
    });
    assert!(player.lightbox_open());
    assert_eq!(player.active_dialog_layer_id(), Some("lb_dlg"));

    let mut harness = Harness::new(1280.0, 720.0);
    for _ in 0..2 {
        let _ = harness.run(&player, Vec::new());
    }

    let close_pos = chrome_center(&harness, &ChromeButton::CloseLightbox);
    let out = harness.run(&player, click(close_pos));
    assert!(
        out.inputs.is_empty(),
        "CloseLightbox must be disabled while a dialog layer is open: {:?}",
        out.inputs
    );
    assert!(player.lightbox_open());

    let out = harness.run(&player, vec![key_event(Key::Escape, Modifiers::NONE)]);
    apply_inputs(&mut player, &out.inputs);
    assert!(!player.dialog_layer_open());
    assert!(player.lightbox_open());

    let _ = harness.run(&player, Vec::new());
    let close_pos = chrome_center(&harness, &ChromeButton::CloseLightbox);
    let out = harness.run(&player, click(close_pos));
    assert!(
        out.inputs.contains(&Input::CloseLightbox),
        "CloseLightbox works again once the dialog closes: {:?}",
        out.inputs
    );
}

#[test]
fn m97_t1_dialog_key_trigger_for_m_and_c_fires_without_opening_chrome() {
    let course = course(json!([
        {
            "id": "s1",
            "title": "One",
            "duration_ms": 10000,
            "objects": [{
                "id": "audio1",
                "name": "Audio",
                "kind": {
                    "type": "audio",
                    "src": "a.wav",
                    "autoplay": false,
                    "captions": "a.vtt"
                },
                "frame": { "x": 0.0, "y": 0.0, "w": 48.0, "h": 48.0 }
            }],
            "layers": [{
                "id": "dlg",
                "name": "Dialog",
                "presentation": "dialog",
                "hide_other_layers": false,
                "objects": [text("dlg_text", "Press M or C", 400.0, 100.0)],
                "triggers": [
                    {
                        "when": { "event": "key_pressed", "key": "m" },
                        "action": { "action": "hide_layer", "layer": "dlg" }
                    },
                    {
                        "when": { "event": "key_pressed", "key": "c" },
                        "action": { "action": "hide_layer", "layer": "dlg" }
                    }
                ]
            }],
            "triggers": [show_on_start("dlg")]
        },
        {
            "id": "s2",
            "title": "Two",
            "duration_ms": 10000,
            "objects": []
        }
    ]));
    let mut player = started(&course);
    assert!(player.dialog_layer_open());

    let mut harness = Harness::new(1280.0, 720.0);
    for _ in 0..2 {
        let _ = harness.run(&player, Vec::new());
    }

    let out = harness.run(&player, vec![key_event(Key::M, Modifiers::NONE)]);
    assert!(
        out.inputs.contains(&Input::KeyPressed { key: "m".into() }),
        "M key_pressed trigger on dialog must fire: {:?}",
        out.inputs
    );
    assert!(
        !harness.frame.drawer_open(),
        "M must not open the outline drawer while a dialog is open"
    );

    let out = harness.run(&player, vec![key_event(Key::C, Modifiers::NONE)]);
    assert!(
        out.inputs.contains(&Input::KeyPressed { key: "c".into() }),
        "C key_pressed trigger on dialog must fire: {:?}",
        out.inputs
    );
    assert!(
        !harness.frame.captions_on(),
        "C must not toggle captions while a dialog is open"
    );

    apply_inputs(&mut player, &out.inputs);
    assert!(!player.dialog_layer_open());
}

#[test]
fn notice_dismiss_leaves_focus_order_only_while_dialog_is_open() {
    let course = dialog_button_course();
    let mut player = started(&course);
    let focus = FocusManager::new();
    let order = |player: &Player<'_>| {
        crate::focus::build_list_with_notice(
            player,
            true,
            false,
            false,
            true,
            false,
            focus.chrome_visibility(),
            focus.drawer_view(),
        )
    };
    let dismiss = FocusTarget::Chrome(ChromeButton::DismissNotice);
    assert_eq!(order(&player).first(), Some(&dismiss));
    player.handle(&Input::Click {
        object: "base_btn".into(),
    });
    assert_eq!(
        order(&player),
        [
            FocusTarget::Object("dlg_a".into()),
            FocusTarget::Object("dlg_b".into()),
        ]
    );
    player.handle(&Input::Key {
        key: "escape".into(),
    });
    assert_eq!(order(&player).first(), Some(&dismiss));
}

#[test]
fn unnamed_dialog_uses_course_chrome_label() {
    let mut c = dialog_button_course();
    // Validation rejects empty layer names. Reuse the same slide plan to
    // exercise the access tree's fallback for a missing or blank label.
    let player = started(&c);
    let plan = player.play_plan();
    let state = player.into_state();
    for name in ["", "   "] {
        c.scenes[0].slides[0].layers[0].name = name.to_owned();
        c.strings.remove("dialogUnnamed");
        for label in ["Dialog", "Fenêtre"] {
            if label != "Dialog" {
                c.strings.insert("dialogUnnamed".into(), label.into());
            }
            let mut p = Player::resume_trusted(&c, state.clone(), &plan).unwrap();
            p.handle(&Input::Click {
                object: "base_btn".into(),
            });
            let tree = access_tree_for(&p);
            let dialog = tree
                .nodes
                .iter()
                .find(|n| n.role == AccessRole::Dialog)
                .unwrap();
            assert_eq!(dialog.label, label);
        }
    }
}

fn escape_dialog(h: &mut Harness, p: &mut Player<'_>) {
    let out = h.run(p, vec![key_event(Key::Escape, Modifiers::NONE)]);
    apply_inputs(p, &out.inputs);
    assert!(!p.dialog_layer_open());
    h.run(p, vec![]);
}

#[test]
fn dialog_keeps_opener_across_lightbox() {
    let c = course(json!([{
        "id": "s1", "title": "Main",
        "objects": [button("first", 20., 20.), button("open", 20., 100.)],
        "layers": [{
            "id": "dlg", "name": "Dialog", "presentation": "dialog",
            "objects": [button("more", 400., 20.)]
        }],
        "triggers": [click_shows("open", "dlg"), {
            "when": {"event": "click", "object": "more"},
            "action": {"action": "lightbox_slide", "slide": "lb"}
        }]
    }, {"id": "lb", "title": "More", "objects": [button("inside", 20., 20.)]}]));
    let mut p = started(&c);
    let mut h = Harness::new(1280., 720.);
    h.run(&p, vec![]);
    let t = h.view.last_transform().unwrap();
    let out = h.run(&p, click(t.to_screen_pos(pos2(70., 120.))));
    apply_inputs(&mut p, &out.inputs);
    h.run(&p, vec![]);
    assert!(p.dialog_layer_open());
    p.handle(&Input::Click {
        object: "more".into(),
    });
    assert!(p.lightbox_open());
    h.run(&p, vec![]);
    p.handle(&Input::CloseLightbox);
    h.run(&p, vec![]);
    assert!(p.dialog_layer_open());
    escape_dialog(&mut h, &mut p);
    assert_eq!(
        h.frame.focus().focused(),
        Some(&FocusTarget::Object("open".into()))
    );
}

fn timed_dialog_course(objects: Value) -> Course {
    course(json!([{
        "id": "s1", "title": "Main", "duration_ms": 10000, "objects": objects,
        "layers": [{
            "id": "dlg", "name": "Dialog", "presentation": "dialog",
            "objects": [button("inside", 400., 20.)]
        }],
        "triggers": [{
            "when": {"event": "timeline_reaches", "ms": 1000},
            "action": {"action": "show_layer", "layer": "dlg"}
        }]
    }]))
}

#[test]
fn timed_dialog_ignores_an_earlier_pointer_click() {
    let c = timed_dialog_course(json!([
        button("first", 20., 20.),
        button("unrelated", 20., 100.)
    ]));
    let mut p = started(&c);
    let mut h = Harness::new(1280., 720.);
    h.run(&p, vec![]);
    let t = h.view.last_transform().unwrap();
    let out = h.run(&p, click(t.to_screen_pos(pos2(70., 120.))));
    apply_inputs(&mut p, &out.inputs);
    assert_eq!(h.view.last_clicked_object(), Some("unrelated"));
    h.run(&p, vec![]);
    let before = h.frame.focus().focused().cloned();
    p.handle(&Input::Tick { ms: 1000 });
    assert!(p.dialog_layer_open());
    h.run(&p, vec![]);
    escape_dialog(&mut h, &mut p);
    assert_eq!(h.frame.focus().focused().cloned(), before);
}

#[test]
fn dialog_closes_blocked_marker_before_first_escape() {
    let c = timed_dialog_course(json!([{
        "id": "pin", "kind": {"type": "marker", "title": "Info"},
        "frame": {"x": 200, "y": 200, "w": 40, "h": 40}
    }]));
    let mut p = started(&c);
    p.handle(&Input::MarkerToggled {
        object: "pin".into(),
    });
    assert_eq!(p.marker_open(), Some("pin"));
    p.handle(&Input::Tick { ms: 1000 });
    assert!(p.dialog_layer_open());
    assert_eq!(p.marker_open(), None);
    let mut h = Harness::new(1280., 720.);
    h.run(&p, vec![]);
    escape_dialog(&mut h, &mut p);
}

#[test]
fn mlowa_l9_stacked_dialogs_keep_openers_across_lightbox() {
    let c = course(json!([
        {
            "id": "s1",
            "title": "Main",
            "objects": [button("first", 20., 20.), button("open1", 20., 100.)],
            "layers": [
                {
                    "id": "dlg1",
                    "name": "First dialog",
                    "presentation": "dialog",
                    "hide_other_layers": false,
                    "objects": [button("dlg1_first", 300., 20.), button("open2", 300., 100.)]
                },
                {
                    "id": "dlg2",
                    "name": "Second dialog",
                    "presentation": "dialog",
                    "hide_other_layers": false,
                    "objects": [button("more", 600., 20.)]
                }
            ],
            "triggers": [
                click_shows("open1", "dlg1"),
                click_shows("open2", "dlg2"),
                {
                    "when": { "event": "click", "object": "more" },
                    "action": { "action": "lightbox_slide", "slide": "lb" }
                }
            ]
        },
        {
            "id": "lb",
            "title": "More",
            "objects": [button("inside", 20., 20.)]
        }
    ]));
    let mut p = started(&c);
    let mut h = Harness::new(1280., 720.);
    h.run(&p, vec![]);
    let t = h.view.last_transform().unwrap();

    // Pointer-click open1 -> dlg1.
    let out = h.run(&p, click(t.to_screen_pos(pos2(70., 120.))));
    apply_inputs(&mut p, &out.inputs);
    h.run(&p, vec![]);
    assert_eq!(p.active_dialog_layer_id(), Some("dlg1"));

    // Pointer-click open2 -> dlg2 stacked on dlg1.
    let out = h.run(&p, click(t.to_screen_pos(pos2(350., 120.))));
    apply_inputs(&mut p, &out.inputs);
    h.run(&p, vec![]);
    assert_eq!(p.active_dialog_layer_id(), Some("dlg2"));

    // Click more inside dlg2 -> open lightbox lb, then close lightbox.
    let out = h.run(&p, click(t.to_screen_pos(pos2(650., 40.))));
    apply_inputs(&mut p, &out.inputs);
    assert!(p.lightbox_open());
    h.run(&p, vec![]);
    p.handle(&Input::CloseLightbox);
    h.run(&p, vec![]);
    assert!(!p.lightbox_open());
    assert_eq!(p.active_dialog_layer_id(), Some("dlg2"));

    // First Escape closes dlg2 -> focus returns to open2.
    let out = h.run(&p, vec![key_event(Key::Escape, Modifiers::NONE)]);
    apply_inputs(&mut p, &out.inputs);
    assert_eq!(p.active_dialog_layer_id(), Some("dlg1"));
    h.run(&p, vec![]);
    assert_eq!(
        h.frame.focus().focused(),
        Some(&FocusTarget::Object("open2".into()))
    );

    // Second Escape closes dlg1 -> focus returns to open1.
    escape_dialog(&mut h, &mut p);
    assert_eq!(
        h.frame.focus().focused(),
        Some(&FocusTarget::Object("open1".into()))
    );
}

#[test]
fn mlowa_l9_jump_from_lightbox_does_not_leak_old_dialog_opener() {
    let c = course(json!([
        {
            "id": "s1",
            "title": "First slide",
            "objects": [button("first", 20., 20.), button("open", 20., 100.)],
            "layers": [{
                "id": "dlg",
                "name": "Slide 1 dialog",
                "presentation": "dialog",
                "objects": [button("more", 400., 20.)]
            }],
            "triggers": [
                click_shows("open", "dlg"),
                {
                    "when": { "event": "click", "object": "more" },
                    "action": { "action": "lightbox_slide", "slide": "lb" }
                }
            ]
        },
        {
            "id": "lb",
            "title": "Lightbox",
            "objects": [button("go", 20., 20.)],
            "triggers": [{
                "when": { "event": "click", "object": "go" },
                "action": { "action": "jump_to_slide", "target": { "id": "s2" } }
            }]
        },
        {
            "id": "s2",
            "title": "Second slide",
            "objects": [button("s2_first", 20., 20.), button("open", 20., 100.)],
            "layers": [{
                "id": "dlg",
                "name": "Slide 2 dialog",
                "presentation": "dialog",
                "objects": [button("s2_dlg_btn", 400., 20.)]
            }],
            "triggers": [show_on_start("dlg")]
        }
    ]));
    let mut p = started(&c);
    let mut h = Harness::new(1280., 720.);
    h.run(&p, vec![]);
    let t = h.view.last_transform().unwrap();

    // Open dlg on s1 via pointer click on "open".
    let out = h.run(&p, click(t.to_screen_pos(pos2(70., 120.))));
    apply_inputs(&mut p, &out.inputs);
    h.run(&p, vec![]);
    assert_eq!(p.active_dialog_layer_id(), Some("dlg"));

    // Open lightbox lb from inside s1's dlg.
    p.handle(&Input::Click {
        object: "more".into(),
    });
    assert!(p.lightbox_open());
    h.run(&p, vec![]);

    // Jump from lightbox lb to s2 (which also shows a dialog named "dlg" on start).
    p.handle(&Input::Click {
        object: "go".into(),
    });
    assert!(!p.lightbox_open());
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s2"));
    assert_eq!(p.active_dialog_layer_id(), Some("dlg"));
    h.run(&p, vec![]);

    // Closing s2's dialog must land on s2_first, never leaking s1's "open".
    escape_dialog(&mut h, &mut p);
    assert_eq!(
        h.frame.focus().focused(),
        Some(&FocusTarget::Object("s2_first".into()))
    );
}

#[test]
fn mlowa_l10_double_click_opened_dialog_returns_focus_to_opener() {
    let c = course(json!([{
        "id": "s1",
        "title": "Main",
        "objects": [button("first", 20., 20.), button("open", 20., 100.)],
        "layers": [{
            "id": "dlg",
            "name": "Dialog",
            "presentation": "dialog",
            "objects": [button("inside", 400., 20.)]
        }],
        "triggers": [{
            "when": { "event": "double_click", "object": "open" },
            "action": { "action": "show_layer", "layer": "dlg" }
        }]
    }]));
    let mut p = started(&c);
    let mut h = Harness::new(1280., 720.);
    h.run(&p, vec![]);
    let t = h.view.last_transform().unwrap();
    let pos = t.to_screen_pos(pos2(70., 120.));

    // First click does not open the dialog.
    let out = h.run(&p, click(pos));
    apply_inputs(&mut p, &out.inputs);
    assert!(!p.dialog_layer_open());

    // Second click within the double-click window opens the dialog.
    let out = h.run(&p, click(pos));
    apply_inputs(&mut p, &out.inputs);
    assert_eq!(p.active_dialog_layer_id(), Some("dlg"));
    assert_eq!(p.dialog_click_opener(), Some("open"));
    h.run(&p, vec![]);

    // Escape closes the dialog and returns focus to "open".
    escape_dialog(&mut h, &mut p);
    assert_eq!(
        h.frame.focus().focused(),
        Some(&FocusTarget::Object("open".into()))
    );
}

#[test]
fn mlowa_l11_marker_inside_dialog_closes_before_dialog_on_escape() {
    let c = course(json!([{
        "id": "s1",
        "title": "Main",
        "objects": [button("open", 20., 20.)],
        "layers": [{
            "id": "dlg",
            "name": "Dialog",
            "presentation": "dialog",
            "objects": [
                button("inside", 400., 20.),
                {
                    "id": "dlg_pin",
                    "kind": { "type": "marker", "title": "Details" },
                    "frame": { "x": 400.0, "y": 120.0, "w": 40.0, "h": 40.0 }
                }
            ]
        }],
        "triggers": [click_shows("open", "dlg")]
    }]));
    let mut p = started(&c);
    p.handle(&Input::Click {
        object: "open".into(),
    });
    assert_eq!(p.active_dialog_layer_id(), Some("dlg"));
    p.handle(&Input::MarkerToggled {
        object: "dlg_pin".into(),
    });
    assert_eq!(p.marker_open(), Some("dlg_pin"));

    let mut h = Harness::new(1280., 720.);
    h.run(&p, vec![]);

    // First Escape closes the marker inside the dialog while keeping the dialog open.
    let out = h.run(&p, vec![key_event(Key::Escape, Modifiers::NONE)]);
    apply_inputs(&mut p, &out.inputs);
    assert_eq!(p.marker_open(), None);
    assert_eq!(p.active_dialog_layer_id(), Some("dlg"));
    h.run(&p, vec![]);

    // Second Escape closes the dialog.
    escape_dialog(&mut h, &mut p);
}
