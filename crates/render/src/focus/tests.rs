use coursecraft_course::Course;
use coursecraft_logic::{Input, Player};
use serde_json::{Value, json};

use super::{
    ChromeButton, ExternalFocus, FocusManager, FocusTarget, build_list, fill_in_id,
    focus_order_candidates, input_text_id,
};

fn course(slides: Value) -> Course {
    let text = json!({
        "schema_version": 1,
        "id": "focus-test",
        "title": "Focus Test",
        "scenes": [{ "id": "sc", "title": "Scene", "slides": slides }]
    })
    .to_string();
    Course::from_json(&text).expect("valid course")
}

fn button(id: &str) -> Value {
    json!({
        "id": id,
        "kind": { "type": "button", "label": id },
        "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 40.0 }
    })
}

fn player(course: &Course) -> Player<'_> {
    let mut player = Player::new(course).expect("valid player");
    player.handle(&Input::Start);
    player
}

fn objects(ids: &[&str]) -> Vec<FocusTarget> {
    ids.iter()
        .map(|id| FocusTarget::Object((*id).to_owned()))
        .collect()
}

/// The transport chrome that follows slide content once the course started.
fn transport() -> Vec<FocusTarget> {
    vec![
        FocusTarget::Chrome(ChromeButton::PlayPause),
        FocusTarget::Chrome(ChromeButton::Replay),
        FocusTarget::Chrome(ChromeButton::Seek),
        FocusTarget::Chrome(ChromeButton::Mute),
        FocusTarget::Chrome(ChromeButton::Volume),
    ]
}

fn with_transport(mut list: Vec<FocusTarget>) -> Vec<FocusTarget> {
    list.extend(transport());
    list
}

#[test]
fn focus_order_objects_come_first_and_ties_keep_default_order() {
    let mut a = button("btn-a");
    a["focus_order"] = json!(1);
    let mut c = button("btn-c");
    c["focus_order"] = json!(1);
    let mut d = button("btn-d");
    d["focus_order"] = json!(2);
    let course = course(json!([{
        "id": "s1",
        "title": "Slide",
        "objects": [a, button("btn-b"), c, d]
    }]));
    let player = player(&course);
    assert_eq!(
        build_list(&player, false, false, false),
        with_transport(objects(&["btn-a", "btn-c", "btn-d", "btn-b"]))
    );
}

#[test]
fn a_bound_fill_in_keeps_only_its_object_stop() {
    let course = {
        let text = json!({
            "schema_version": 1,
            "id": "bound-focus",
            "title": "Bound Focus",
            "variables": [{ "name": "ans", "value": "" }],
            "scenes": [{ "id": "sc", "title": "Scene", "slides": [{
                "id": "s1",
                "title": "Slide",
                "objects": [
                    { "id": "entry", "kind": { "type": "text_entry", "variable": "ans" },
                      "frame": { "x": 100, "y": 100, "w": 300, "h": 50 } }
                ],
                "question": {
                    "kind": "fill_in", "prompt": "Capital?", "choices": [],
                    "accepted": ["Paris"], "input_object": "entry"
                }
            }] }]
        })
        .to_string();
        Course::from_json(&text).expect("valid bound course")
    };
    let player = player(&course);
    let list = build_list(&player, false, false, false);
    assert!(
        list.contains(&FocusTarget::Object("entry".to_owned())),
        "the bound object is the stop: {list:?}"
    );
    assert!(
        !list.contains(&FocusTarget::FillIn),
        "no separate fill-in stop: {list:?}"
    );
}

#[test]
fn decorative_objects_are_never_focusable() {
    let mut hidden = button("btn-decorative");
    hidden["decorative"] = json!(true);
    let course = course(json!([{
        "id": "s1",
        "title": "Slide",
        "objects": [hidden, button("btn-real")]
    }]));
    let player = player(&course);
    assert_eq!(
        build_list(&player, false, false, false),
        with_transport(objects(&["btn-real"]))
    );
}

#[test]
fn locked_question_drops_its_controls() {
    let course = course(json!([{
        "id": "s1",
        "title": "Question",
        "objects": [button("btn-submit")],
        "question": {
            "kind": "multiple_choice",
            "prompt": "Pick one",
            "choices": [
                { "id": "a", "text": "A" },
                { "id": "b", "text": "B", "correct": true }
            ],
            "attempts": 1
        },
        "triggers": [{
            "action": { "action": "submit_question" },
            "when": { "event": "submit" }
        }]
    }]));
    let mut player = player(&course);
    assert_eq!(
        build_list(&player, false, false, false),
        with_transport(vec![
            FocusTarget::Choice("a".into()),
            FocusTarget::Choice("b".into()),
            FocusTarget::Object("btn-submit".into()),
        ])
    );
    player.handle(&Input::SelectChoice { choice: "b".into() });
    player.handle(&Input::Submit);
    assert!(player.question_locked());
    assert_eq!(
        build_list(&player, false, false, false),
        with_transport(objects(&["btn-submit"]))
    );
}

#[test]
fn prevent_base_clicks_removes_base_objects() {
    let course = course(json!([{
        "id": "s1",
        "title": "Layers",
        "objects": [
            button("btn-base"),
            {
                "id": "btn-open",
                "kind": { "type": "button", "label": "Open" },
                "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 40.0 }
            }
        ],
        "layers": [{
            "id": "l1",
            "name": "Layer",
            "prevent_base_clicks": true,
            "objects": [button("btn-layer")]
        }],
        "triggers": [{
            "action": { "action": "show_layer", "layer": "l1" },
            "when": { "event": "click", "object": "btn-open" }
        }]
    }]));
    let mut player = player(&course);
    assert_eq!(
        build_list(&player, false, false, false),
        with_transport(objects(&["btn-base", "btn-open"]))
    );
    player.handle(&Input::Click {
        object: "btn-open".into(),
    });
    assert_eq!(
        build_list(&player, false, false, false),
        with_transport(objects(&["btn-layer"]))
    );
}

#[test]
fn prevent_base_clicks_removes_base_question_controls() {
    let course = course(json!([{
        "id": "s1",
        "title": "Question",
        "objects": [button("btn-open")],
        "question": {
            "kind": "multiple_choice",
            "prompt": "Pick one",
            "choices": [
                { "id": "a", "text": "A" },
                { "id": "b", "text": "B", "correct": true }
            ],
            "attempts": 2
        },
        "layers": [{
            "id": "l1",
            "name": "Layer",
            "prevent_base_clicks": true,
            "objects": [button("btn-layer")]
        }],
        "triggers": [{
            "action": { "action": "show_layer", "layer": "l1" },
            "when": { "event": "click", "object": "btn-open" }
        }]
    }]));
    let mut player = player(&course);
    assert!(build_list(&player, false, false, false).contains(&FocusTarget::Choice("a".into())));
    player.handle(&Input::Click {
        object: "btn-open".into(),
    });
    assert!(player.base_clicks_prevented());
    assert_eq!(
        build_list(&player, false, false, false),
        with_transport(objects(&["btn-layer"]))
    );
}

#[test]
fn slide_change_resets_focus_to_the_first_item() {
    let course = course(json!([
        { "id": "s1", "title": "One", "objects": [button("btn-one")] },
        { "id": "s2", "title": "Two", "objects": [button("btn-two")] }
    ]));
    let mut player = player(&course);
    let mut focus = FocusManager::new();
    focus.rebuild(&player, false, false, false);
    assert_eq!(
        focus.focused(),
        Some(&FocusTarget::Object("btn-one".into()))
    );

    player.handle(&Input::Next);
    focus.rebuild(&player, false, false, false);
    assert_eq!(
        focus.focused(),
        Some(&FocusTarget::Object("btn-two".into()))
    );
}

#[test]
fn layer_shown_focuses_its_first_item_and_hidden_falls_back() {
    let course = course(json!([{
        "id": "s1",
        "title": "Layers",
        "objects": [button("btn-base")],
        "layers": [{
            "id": "l1",
            "name": "Layer",
            "objects": [button("btn-layer")]
        }],
        "triggers": [
            {
                "action": { "action": "show_layer", "layer": "l1" },
                "when": { "event": "click", "object": "btn-base" }
            },
            {
                "action": { "action": "hide_layer", "layer": "l1" },
                "when": { "event": "click", "object": "btn-layer" }
            }
        ]
    }]));
    let mut player = player(&course);
    let mut focus = FocusManager::new();
    focus.rebuild(&player, false, false, false);
    assert_eq!(
        focus.focused(),
        Some(&FocusTarget::Object("btn-base".into()))
    );

    player.handle(&Input::Click {
        object: "btn-base".into(),
    });
    focus.rebuild(&player, false, false, false);
    assert_eq!(
        focus.focused(),
        Some(&FocusTarget::Object("btn-layer".into()))
    );

    player.handle(&Input::Click {
        object: "btn-layer".into(),
    });
    focus.rebuild(&player, false, false, false);
    assert_eq!(
        focus.focused(),
        Some(&FocusTarget::Object("btn-base".into()))
    );
}

#[test]
fn sequence_controls_only_offer_moves_that_can_happen() {
    let course = course(json!([{
        "id": "s1",
        "title": "Sequence",
        "objects": [],
        "question": {
            "kind": "sequence",
            "prompt": "Order",
            "choices": [
                { "id": "one", "text": "One" },
                { "id": "two", "text": "Two" },
                { "id": "three", "text": "Three" }
            ]
        }
    }]));
    let mut player = player(&course);
    let list = build_list(&player, false, false, false);
    assert_eq!(
        list.len(),
        9,
        "four question controls plus transport chrome"
    );
    let first = player
        .sequence_order()
        .first()
        .cloned()
        .expect("first item");
    assert_eq!(
        list.first(),
        Some(&FocusTarget::SequenceMove {
            choice: first.clone(),
            up: false
        })
    );

    let mut focus = FocusManager::new();
    focus.rebuild(&player, false, false, false);
    // The learner pressed the control, so focus no longer tracks the first item.
    focus.auto_first = false;
    let last = player.sequence_order().len().saturating_sub(1);
    player.handle(&Input::SequenceMoved {
        choice: first.clone(),
        to: last,
    });
    focus.rebuild(&player, false, false, false);
    assert_eq!(
        focus.focused(),
        Some(&FocusTarget::SequenceMove {
            choice: first,
            up: true
        }),
        "the down move is gone, so focus keeps the same choice on its other direction"
    );
}

#[test]
fn drawer_open_traps_focus_and_escape_returns_to_outline() {
    let course = course(json!([
        { "id": "s1", "title": "One", "objects": [button("btn-one")] },
        { "id": "s2", "title": "Two", "objects": [button("btn-two")] }
    ]));
    let player = player(&course);
    let mut focus = FocusManager::new();
    focus.rebuild(&player, true, true, false);
    assert_eq!(
        focus.focused(),
        Some(&FocusTarget::Object("btn-one".into()))
    );

    focus.rebuild(&player, true, true, true);
    assert_eq!(
        focus.list(),
        &[
            FocusTarget::Chrome(ChromeButton::DrawerClose),
            FocusTarget::Chrome(ChromeButton::DrawerRow("s1".into())),
            FocusTarget::Chrome(ChromeButton::DrawerRow("s2".into())),
        ]
    );
    assert_eq!(
        focus.focused(),
        Some(&FocusTarget::Chrome(ChromeButton::DrawerClose))
    );

    focus.rebuild(&player, true, true, false);
    assert_eq!(
        focus.focused(),
        Some(&FocusTarget::Chrome(ChromeButton::Outline))
    );
}

fn update(
    ctx: &egui::Context,
    focus: &mut FocusManager,
    player: &Player<'_>,
    events: Vec<egui::Event>,
) -> Vec<Input> {
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(800.0, 450.0),
        )),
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

fn real_key(key: egui::Key) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}

fn focus_on(
    ctx: &egui::Context,
    focus: &mut FocusManager,
    player: &Player<'_>,
    target: FocusTarget,
) {
    focus.external(ExternalFocus::Focused(target));
    let _ = update(ctx, focus, player, Vec::new());
}

fn same_as_key(course: &Course, target: FocusTarget, key: egui::Key) {
    let player = player(course);
    let ctx = egui::Context::default();
    let mut real = FocusManager::new();
    focus_on(&ctx, &mut real, &player, target.clone());
    let real_inputs = update(&ctx, &mut real, &player, vec![real_key(key)]);

    let ctx = egui::Context::default();
    let mut external = FocusManager::new();
    focus_on(&ctx, &mut external, &player, target);
    external.external(ExternalFocus::Key { key, shift: false });
    let external_inputs = update(&ctx, &mut external, &player, Vec::new());

    assert_eq!(real_inputs, external_inputs, "key {key:?}");
    assert_eq!(real.focused(), external.focused());
    assert_eq!(real.keyboard_mode(), external.keyboard_mode());
}

#[test]
fn external_object_focus_and_activation_match_the_keyboard() {
    let course = course(json!([{
        "id": "s1",
        "title": "Slide",
        "objects": [button("btn-a"), button("btn-b")]
    }]));
    let player = player(&course);
    let ctx = egui::Context::default();
    let mut focus = FocusManager::new();
    let mut drawer = false;

    focus_on(
        &ctx,
        &mut focus,
        &player,
        FocusTarget::Object("btn-b".into()),
    );
    assert_eq!(focus.focused(), Some(&FocusTarget::Object("btn-b".into())));
    assert!(focus.keyboard_mode());

    focus.external(ExternalFocus::Activated(FocusTarget::Object(
        "btn-b".into(),
    )));
    let mut emitted = Vec::new();
    focus.process_external(&player, &mut drawer, &mut emitted);
    assert_eq!(
        emitted,
        vec![Input::Click {
            object: "btn-b".into()
        }]
    );
}

#[test]
fn external_choice_activation_matches_enter() {
    let course = course(json!([{
        "id": "s1",
        "title": "Choice",
        "objects": [],
        "question": {
            "kind": "multiple_choice",
            "prompt": "Pick",
            "choices": [
                { "id": "a", "text": "A", "correct": true },
                { "id": "b", "text": "B" }
            ]
        }
    }]));
    let player = player(&course);
    let mut focus = FocusManager::new();
    let mut drawer = false;
    focus.rebuild(&player, false, false, false);
    focus.external(ExternalFocus::Activated(FocusTarget::Choice("b".into())));
    let mut emitted = Vec::new();
    focus.process_external(&player, &mut drawer, &mut emitted);
    assert_eq!(emitted, vec![Input::SelectChoice { choice: "b".into() }]);
}

#[test]
fn external_text_and_match_emit_the_same_inputs() {
    let course = course(json!([{
        "id": "s1",
        "title": "Question",
        "objects": [],
        "question": {
            "kind": "matching",
            "prompt": "Match",
            "choices": [],
            "pairs": [
                { "id": "a", "left": "Left A", "right": "Right A" },
                { "id": "b", "left": "Left B", "right": "Right B" }
            ]
        }
    }]));
    let player = player(&course);
    let mut focus = FocusManager::new();
    let mut drawer = false;
    focus.rebuild(&player, false, false, false);
    focus.external(ExternalFocus::Text("typed".into()));
    focus.external(ExternalFocus::Match {
        left: "a".into(),
        right: Some("b".into()),
    });
    let mut emitted = Vec::new();
    focus.process_external(&player, &mut drawer, &mut emitted);
    assert_eq!(
        emitted,
        vec![
            Input::TextEntered {
                text: "typed".into()
            },
            Input::MatchSelected {
                left: "a".into(),
                right: Some("b".into())
            },
        ]
    );
}

#[test]
fn external_blur_turns_keyboard_mode_off() {
    let course = course(json!([{
        "id": "s1",
        "title": "Slide",
        "objects": [button("btn-a")]
    }]));
    let player = player(&course);
    let mut focus = FocusManager::new();
    let mut drawer = false;
    focus.rebuild(&player, false, false, false);
    focus.external(ExternalFocus::Focused(FocusTarget::Object("btn-a".into())));
    let mut emitted = Vec::new();
    focus.process_external(&player, &mut drawer, &mut emitted);
    assert!(focus.keyboard_mode());
    focus.external(ExternalFocus::Blurred);
    focus.process_external(&player, &mut drawer, &mut emitted);
    assert!(!focus.keyboard_mode());
}

#[test]
fn external_enter_matches_the_keyboard_on_an_object() {
    let course = course(json!([{
        "id": "s1",
        "title": "Slide",
        "objects": [button("btn-a")]
    }]));
    same_as_key(
        &course,
        FocusTarget::Object("btn-a".into()),
        egui::Key::Enter,
    );
}

#[test]
fn external_space_matches_the_keyboard_on_a_choice() {
    let course = course(json!([{
        "id": "s1",
        "title": "Choice",
        "objects": [],
        "question": {
            "kind": "multiple_choice",
            "prompt": "Pick",
            "choices": [
                { "id": "a", "text": "A", "correct": true },
                { "id": "b", "text": "B" }
            ]
        }
    }]));
    same_as_key(&course, FocusTarget::Choice("a".into()), egui::Key::Space);
}

#[test]
fn external_arrow_matches_the_keyboard_on_a_matching_row() {
    let course = course(json!([{
        "id": "s1",
        "title": "Match",
        "objects": [],
        "question": {
            "kind": "matching",
            "prompt": "Match",
            "choices": [],
            "pairs": [
                { "id": "a", "left": "Left A", "right": "Right A" },
                { "id": "b", "left": "Left B", "right": "Right B" }
            ]
        }
    }]));
    same_as_key(
        &course,
        FocusTarget::MatchRow("a".into()),
        egui::Key::ArrowDown,
    );
}

#[test]
fn external_enter_matches_the_keyboard_on_a_sequence_move() {
    let course = course(json!([{
        "id": "s1",
        "title": "Sequence",
        "objects": [],
        "question": {
            "kind": "sequence",
            "prompt": "Order",
            "choices": [
                { "id": "one", "text": "One" },
                { "id": "two", "text": "Two" }
            ]
        }
    }]));
    let player = player(&course);
    let first = player.sequence_order().first().cloned().expect("first");
    same_as_key(
        &course,
        FocusTarget::SequenceMove {
            choice: first,
            up: false,
        },
        egui::Key::Enter,
    );
}

#[test]
fn external_space_starts_a_keyboard_drag() {
    let course = course(json!([{
        "id": "s1",
        "title": "Drag",
        "objects": [
            { "id": "item", "kind": { "type": "text", "text": "Apple" }, "frame": { "x": 0.0, "y": 0.0, "w": 10.0, "h": 10.0 } },
            { "id": "target", "kind": { "type": "text", "text": "Fruit" }, "frame": { "x": 20.0, "y": 0.0, "w": 10.0, "h": 10.0 } }
        ],
        "question": {
            "kind": "drag_drop",
            "prompt": "Drag",
            "choices": [],
            "drag_items": [{ "item": "item", "target": "target" }],
            "drop_targets": ["target"]
        }
    }]));
    let player = player(&course);
    let ctx = egui::Context::default();
    let mut focus = FocusManager::new();
    focus_on(
        &ctx,
        &mut focus,
        &player,
        FocusTarget::DragItem("item".into()),
    );
    focus.external(ExternalFocus::Key {
        key: egui::Key::Space,
        shift: false,
    });
    let _ = update(&ctx, &mut focus, &player, Vec::new());
    assert_eq!(focus.drag_visual().map(|d| d.item), Some("item".to_owned()));
}

#[test]
fn a_focused_draggable_object_is_picked_up_and_dropped_with_the_keyboard() {
    let course = course(json!([{
        "id": "s1",
        "title": "Slide",
        "objects": [
            { "id": "card", "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
              "frame": { "x": 100.0, "y": 100.0, "w": 80.0, "h": 60.0 },
              "drag": { "targets": ["bin", "other"] } },
            { "id": "bin", "kind": { "type": "shape", "shape": "rectangle", "fill": "#334455" },
              "frame": { "x": 400.0, "y": 300.0, "w": 100.0, "h": 100.0 } },
            { "id": "other", "kind": { "type": "shape", "shape": "rectangle", "fill": "#556677" },
              "frame": { "x": 400.0, "y": 500.0, "w": 100.0, "h": 100.0 } }
        ]
    }]));
    let player = player(&course);
    let ctx = egui::Context::default();
    let mut focus = FocusManager::new();
    focus_on(
        &ctx,
        &mut focus,
        &player,
        FocusTarget::Object("card".into()),
    );
    assert_eq!(
        focus.focused(),
        Some(&FocusTarget::Object("card".into())),
        "the draggable object is in the focus list"
    );

    let inputs = update(&ctx, &mut focus, &player, vec![real_key(egui::Key::Space)]);
    assert_eq!(
        inputs,
        vec![Input::DragOver {
            item: "card".into(),
            target: Some("bin".into()),
        }],
        "picking up emits DragOver for the initial target"
    );
    assert_eq!(focus.drag_visual().map(|d| d.item), Some("card".to_owned()));
    assert_eq!(
        focus.drag_visual().and_then(|d| d.target),
        Some("bin".to_owned()),
        "the first listed target is the initial one"
    );

    let inputs = update(&ctx, &mut focus, &player, vec![real_key(egui::Key::Space)]);
    assert_eq!(
        inputs,
        vec![Input::ObjectDropped {
            object: "card".into(),
            x: 410.0,
            y: 320.0,
        }]
    );
    assert!(focus.drag_visual().is_none());

    // Arrows cycle through the listed targets.
    let _ = update(&ctx, &mut focus, &player, vec![real_key(egui::Key::Space)]);
    let _ = update(
        &ctx,
        &mut focus,
        &player,
        vec![real_key(egui::Key::ArrowRight)],
    );
    assert_eq!(
        focus.drag_visual().and_then(|d| d.target),
        Some("other".to_owned())
    );
    let inputs = update(&ctx, &mut focus, &player, vec![real_key(egui::Key::Space)]);
    assert_eq!(
        inputs,
        vec![Input::ObjectDropped {
            object: "card".into(),
            x: 410.0,
            y: 520.0,
        }]
    );

    // Escape cancels a pick-up and clears drag_over.
    let _ = update(&ctx, &mut focus, &player, vec![real_key(egui::Key::Space)]);
    assert!(focus.drag_visual().is_some());
    let inputs = update(&ctx, &mut focus, &player, vec![real_key(egui::Key::Escape)]);
    assert_eq!(
        inputs,
        vec![Input::DragOver {
            item: "card".into(),
            target: None,
        }]
    );
    assert!(focus.drag_visual().is_none());
}

#[test]
fn the_notice_button_leads_the_list_even_with_the_drawer_open() {
    let course = course(json!([
        { "id": "s1", "title": "One", "objects": [button("btn-one")] },
        { "id": "s2", "title": "Two", "objects": [button("btn-two")] }
    ]));
    let player = player(&course);
    let mut focus = FocusManager::new();
    focus.set_notice_visible(true);

    focus.rebuild(&player, true, true, false);
    assert_eq!(
        focus.list().first(),
        Some(&FocusTarget::Chrome(ChromeButton::DismissNotice)),
        "the dismiss button is first while a notice is showing"
    );

    focus.rebuild(&player, true, true, true);
    assert_eq!(
        focus.list(),
        &[
            FocusTarget::Chrome(ChromeButton::DismissNotice),
            FocusTarget::Chrome(ChromeButton::DrawerClose),
            FocusTarget::Chrome(ChromeButton::DrawerRow("s1".into())),
            FocusTarget::Chrome(ChromeButton::DrawerRow("s2".into())),
        ]
    );

    focus.set_notice_visible(false);
    focus.rebuild(&player, true, true, false);
    assert!(
        !focus
            .list()
            .contains(&FocusTarget::Chrome(ChromeButton::DismissNotice))
    );
}

#[test]
fn enter_on_the_notice_button_dismisses_it() {
    let course = course(json!([{ "id": "s1", "title": "One", "objects": [button("btn-one")] }]));
    let player = player(&course);
    let ctx = egui::Context::default();
    let mut focus = FocusManager::new();
    focus.set_notice_visible(true);
    focus_on(
        &ctx,
        &mut focus,
        &player,
        FocusTarget::Chrome(ChromeButton::DismissNotice),
    );

    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(800.0, 450.0),
        )),
        events: vec![real_key(egui::Key::Enter)],
        ..Default::default()
    };
    let mut dismissed = false;
    let full = ctx.run_ui(raw, |ui| {
        let mut drawer = false;
        let mut captions_on = false;
        let inputs = focus.update_with_captions(
            ui,
            &player,
            super::ChromeOptions {
                show_nav: true,
                show_menu: true,
            },
            &mut drawer,
            None,
            &mut captions_on,
            &mut dismissed,
        );
        assert!(inputs.is_empty(), "dismissing sends no runtime input");
    });
    full.drop_without_applying_deltas();
    assert!(
        dismissed,
        "Enter on the dismiss button dismisses the notice"
    );
}

fn input_course(kind: Value, variable: Value) -> Course {
    Course::from_json(
        &json!({
            "schema_version": 1,
            "id": "input-focus",
            "title": "Input Focus",
            "variables": [variable],
            "scenes": [{ "id": "sc", "title": "Scene", "slides": [{
                "id": "s1",
                "title": "Slide",
                "objects": [{
                    "id": "input",
                    "kind": kind,
                    "frame": { "x": 0.0, "y": 0.0, "w": 200.0, "h": 40.0 }
                }]
            }] }]
        })
        .to_string(),
    )
    .expect("valid input course")
}

fn shift_key(key: egui::Key) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::SHIFT,
    }
}

#[test]
fn marker_enter_toggles_and_escape_closes() {
    let course = course(json!([{
        "id": "s1",
        "title": "Slide",
        "objects": [{
            "id": "marker",
            "kind": { "type": "marker", "title": "Info" },
            "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 }
        }]
    }]));
    let mut player = player(&course);
    let ctx = egui::Context::default();
    let mut focus = FocusManager::new();
    focus_on(
        &ctx,
        &mut focus,
        &player,
        FocusTarget::Object("marker".into()),
    );
    let inputs = update(&ctx, &mut focus, &player, vec![real_key(egui::Key::Enter)]);
    assert_eq!(
        inputs,
        vec![Input::MarkerToggled {
            object: "marker".into()
        }]
    );
    for input in inputs {
        player.handle(&input);
    }
    assert_eq!(player.marker_open(), Some("marker"));
    assert_eq!(
        update(&ctx, &mut focus, &player, vec![real_key(egui::Key::Escape)]),
        vec![Input::MarkersClosed]
    );
}

#[test]
fn focusing_a_partly_hidden_child_scrolls_its_panel() {
    let course = course(json!([{
        "id": "s1",
        "title": "Slide",
        "objects": [
            { "id": "panel",
              "kind": { "type": "scroll_panel", "content_height": 600.0 },
              "frame": { "x": 100.0, "y": 100.0, "w": 300.0, "h": 200.0 } },
            { "id": "child", "panel": "panel",
              "kind": { "type": "button", "label": "Child" },
              "frame": { "x": 120.0, "y": 280.0, "w": 100.0, "h": 50.0 } }
        ]
    }]));
    let mut player = player(&course);
    let ctx = egui::Context::default();
    let mut focus = FocusManager::new();
    focus_on(
        &ctx,
        &mut focus,
        &player,
        FocusTarget::Object("child".into()),
    );
    let inputs = update(&ctx, &mut focus, &player, Vec::new());
    let scroll = inputs
        .iter()
        .find_map(|input| match input {
            Input::PanelScrolled { object, offset } if object == "panel" => Some(*offset),
            _ => None,
        })
        .expect("the panel scrolls the focused child into view");
    assert!((scroll - 30.0).abs() < 1e-4, "{scroll}");
    for input in inputs {
        player.handle(&input);
    }
    assert!((player.panel_offset("panel") - 30.0).abs() < 1e-4);
}

#[test]
fn slider_arrow_keys_step_and_home_end_jump() {
    let course = input_course(
        json!({ "type": "slider", "variable": "n", "min": 0, "max": 10, "step": 2 }),
        json!({ "name": "n", "value": 0 }),
    );
    let mut player = player(&course);
    let ctx = egui::Context::default();
    let mut focus = FocusManager::new();
    focus_on(
        &ctx,
        &mut focus,
        &player,
        FocusTarget::Object("input".into()),
    );
    let step = update(
        &ctx,
        &mut focus,
        &player,
        vec![real_key(egui::Key::ArrowRight)],
    );
    assert_eq!(
        step,
        vec![Input::SetInputValue {
            object: "input".into(),
            value: coursecraft_course::Value::Number(2.0),
        }]
    );
    for input in step {
        player.handle(&input);
    }
    let ten = update(
        &ctx,
        &mut focus,
        &player,
        vec![shift_key(egui::Key::ArrowRight)],
    );
    assert_eq!(
        ten,
        vec![Input::SetInputValue {
            object: "input".into(),
            value: coursecraft_course::Value::Number(10.0),
        }]
    );
    for input in ten {
        player.handle(&input);
    }
    let home = update(&ctx, &mut focus, &player, vec![real_key(egui::Key::Home)]);
    assert_eq!(
        home,
        vec![Input::SetInputValue {
            object: "input".into(),
            value: coursecraft_course::Value::Number(0.0),
        }]
    );
    for input in home {
        player.handle(&input);
    }
    assert_eq!(
        update(&ctx, &mut focus, &player, vec![real_key(egui::Key::End)]),
        vec![Input::SetInputValue {
            object: "input".into(),
            value: coursecraft_course::Value::Number(10.0),
        }]
    );
}

#[test]
fn checkbox_space_toggles_and_radio_arrows_move_the_selection() {
    let course = input_course(
        json!({ "type": "checkbox", "variable": "on", "label": "On" }),
        json!({ "name": "on", "value": false }),
    );
    let checkbox_player = player(&course);
    let ctx = egui::Context::default();
    let mut focus = FocusManager::new();
    focus_on(
        &ctx,
        &mut focus,
        &checkbox_player,
        FocusTarget::Object("input".into()),
    );
    assert_eq!(
        update(
            &ctx,
            &mut focus,
            &checkbox_player,
            vec![real_key(egui::Key::Space)]
        ),
        vec![Input::SetInputValue {
            object: "input".into(),
            value: coursecraft_course::Value::Bool(true),
        }]
    );

    let course = input_course(
        json!({ "type": "radio_group", "variable": "choice", "options": [
            { "label": "A", "value": "a" },
            { "label": "B", "value": "b" }
        ] }),
        json!({ "name": "choice", "value": "a" }),
    );
    let mut radio_player = player(&course);
    let ctx = egui::Context::default();
    let mut focus = FocusManager::new();
    focus_on(
        &ctx,
        &mut focus,
        &radio_player,
        FocusTarget::Object("input".into()),
    );
    let down = update(
        &ctx,
        &mut focus,
        &radio_player,
        vec![real_key(egui::Key::ArrowDown)],
    );
    assert_eq!(
        down,
        vec![Input::SetInputValue {
            object: "input".into(),
            value: coursecraft_course::Value::Text("b".into()),
        }]
    );
    for input in down {
        radio_player.handle(&input);
    }
    assert_eq!(
        update(
            &ctx,
            &mut focus,
            &radio_player,
            vec![real_key(egui::Key::ArrowRight)],
        ),
        vec![Input::SetInputValue {
            object: "input".into(),
            value: coursecraft_course::Value::Text("a".into()),
        }]
    );
}

#[test]
fn enter_in_an_essay_reaches_the_text_box_and_keeps_focus() {
    let course = course(json!([{
        "id": "s1",
        "title": "Essay",
        "objects": [],
        "question": {
            "kind": "essay",
            "prompt": "Tell us more",
            "choices": []
        }
    }]));
    let player = player(&course);
    let ctx = egui::Context::default();
    let mut focus = FocusManager::new();
    focus_on(&ctx, &mut focus, &player, FocusTarget::FillIn);

    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(800.0, 450.0),
        )),
        events: vec![real_key(egui::Key::Enter)],
        ..Default::default()
    };
    let mut drawer = false;
    let mut enter_left = false;
    let full = ctx.run_ui(raw, |ui| {
        let inputs = focus.update(ui, &player, true, false, &mut drawer, None);
        assert!(inputs.is_empty(), "Enter must not submit: {inputs:?}");
        enter_left = ui.input(|i| i.key_pressed(egui::Key::Enter));
    });
    full.drop_without_applying_deltas();
    assert!(
        enter_left,
        "Enter was swallowed before the essay box saw it"
    );
    assert_eq!(focus.focused(), Some(&FocusTarget::FillIn));
}

#[test]
fn enter_in_a_numeric_field_submits_the_question() {
    let course = course(json!([{
        "id": "s1",
        "title": "Number",
        "objects": [button("btn-submit")],
        "question": {
            "kind": "numeric",
            "prompt": "How many?",
            "choices": [],
            "numeric_answers": [{ "condition": "equal_to", "value": 42 }]
        },
        "triggers": [{
            "action": { "action": "submit_question" },
            "when": { "event": "click", "object": "btn-submit" }
        }]
    }]));
    let player = player(&course);
    let ctx = egui::Context::default();
    let mut focus = FocusManager::new();
    focus_on(&ctx, &mut focus, &player, FocusTarget::FillIn);

    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(800.0, 450.0),
        )),
        events: vec![real_key(egui::Key::Enter)],
        ..Default::default()
    };
    let mut drawer = false;
    let full = ctx.run_ui(raw, |ui| {
        let inputs = focus.update(ui, &player, true, false, &mut drawer, None);
        assert_eq!(
            inputs,
            vec![Input::Click {
                object: "btn-submit".into()
            }],
            "Enter in the numeric field presses the slide's submit control"
        );
    });
    full.drop_without_applying_deltas();
}

#[test]
fn enter_in_a_pointer_focused_numeric_field_submits_not_the_keyboard_focus() {
    let course = course(json!([{
        "id": "s1",
        "title": "Number",
        "objects": [button("btn-other"), button("btn-submit")],
        "question": {
            "kind": "numeric",
            "prompt": "How many?",
            "choices": [],
            "numeric_answers": [{ "condition": "equal_to", "value": 42 }]
        },
        "triggers": [{
            "action": { "action": "submit_question" },
            "when": { "event": "click", "object": "btn-submit" }
        }]
    }]));
    let player = player(&course);
    let ctx = egui::Context::default();
    let mut focus = FocusManager::new();
    // Keyboard focus sits on an unrelated button, then the learner clicks
    // into the numeric field: the click turns keyboard mode off and gives
    // the field egui focus, without moving the keyboard focus identity.
    focus_on(
        &ctx,
        &mut focus,
        &player,
        FocusTarget::Object("btn-other".into()),
    );
    let _ = update(
        &ctx,
        &mut focus,
        &player,
        vec![egui::Event::PointerButton {
            pos: egui::pos2(10.0, 10.0),
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    assert_eq!(
        focus.focused(),
        Some(&FocusTarget::Object("btn-other".into())),
        "a pointer click does not move keyboard focus"
    );
    ctx.memory_mut(|m| m.request_focus(fill_in_id()));
    // Draw the field once, as the slide view does, so egui registers the
    // focus as a text edit's (this is what lets Enter reach the field
    // instead of only revealing the keyboard ring).
    let mut dummy = String::new();
    let mut drawer = false;
    let full = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(800.0, 450.0),
            )),
            ..Default::default()
        },
        |ui| {
            let _ = focus.update(ui, &player, true, false, &mut drawer, None);
            let _ = egui::TextEdit::singleline(&mut dummy)
                .id(fill_in_id())
                .show(ui);
        },
    );
    full.drop_without_applying_deltas();
    assert!(
        ctx.text_edit_focused(),
        "the numeric field holds egui focus"
    );

    let inputs = update(&ctx, &mut focus, &player, vec![real_key(egui::Key::Enter)]);
    assert_eq!(
        inputs,
        vec![Input::Click {
            object: "btn-submit".into()
        }],
        "Enter in the clicked numeric field presses submit, not the other button"
    );
    assert_eq!(
        focus.focused(),
        Some(&FocusTarget::Object("btn-other".into())),
        "submitting does not steal the keyboard focus identity"
    );
}

#[test]
fn tabbing_away_from_a_clicked_numeric_field_gives_enter_back_to_the_button() {
    let course = course(json!([{
        "id": "s1",
        "title": "Number",
        "objects": [button("btn-other"), button("btn-submit")],
        "question": {
            "kind": "numeric",
            "prompt": "How many?",
            "choices": [],
            "numeric_answers": [{ "condition": "equal_to", "value": 42 }]
        },
        "triggers": [{
            "action": { "action": "submit_question" },
            "when": { "event": "click", "object": "btn-submit" }
        }]
    }, {
        "id": "s2",
        "title": "Second",
        "objects": []
    }]));
    let player = player(&course);
    let ctx = egui::Context::default();
    let mut focus = FocusManager::new();
    focus_on(
        &ctx,
        &mut focus,
        &player,
        FocusTarget::Object("btn-other".into()),
    );
    // Click into the numeric field: keyboard mode off, field holds egui
    // focus, keyboard focus identity stays on the other button.
    let _ = update(
        &ctx,
        &mut focus,
        &player,
        vec![egui::Event::PointerButton {
            pos: egui::pos2(10.0, 10.0),
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    ctx.memory_mut(|m| m.request_focus(fill_in_id()));
    let mut dummy = String::new();
    let mut drawer = false;
    let full = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(800.0, 450.0),
            )),
            ..Default::default()
        },
        |ui| {
            let _ = focus.update(ui, &player, true, false, &mut drawer, None);
            let _ = egui::TextEdit::singleline(&mut dummy)
                .id(fill_in_id())
                .show(ui);
        },
    );
    full.drop_without_applying_deltas();
    assert!(
        ctx.text_edit_focused(),
        "the numeric field holds egui focus"
    );

    // Tab reveals the ring on the other button and surrenders the field.
    let _ = update(&ctx, &mut focus, &player, vec![real_key(egui::Key::Tab)]);
    assert!(
        !ctx.memory(|m| m.has_focus(fill_in_id())),
        "tabbing away surrenders the clicked field's egui focus"
    );
    assert_eq!(
        focus.focused(),
        Some(&FocusTarget::Object("btn-other".into()))
    );
    let inputs = update(&ctx, &mut focus, &player, vec![real_key(egui::Key::Enter)]);
    assert_eq!(
        inputs,
        vec![Input::Click {
            object: "btn-other".into()
        }],
        "Enter activates the ring's button, not the field's submit control"
    );

    // And it stays surrendered: tabbing on to Next lets Enter go there.
    for _ in 0..32 {
        if focus.focused() == Some(&FocusTarget::Chrome(ChromeButton::Next)) {
            break;
        }
        let _ = update(&ctx, &mut focus, &player, vec![real_key(egui::Key::Tab)]);
    }
    assert_eq!(
        focus.focused(),
        Some(&FocusTarget::Chrome(ChromeButton::Next)),
        "tabbing eventually reaches Next"
    );
    let inputs = update(&ctx, &mut focus, &player, vec![real_key(egui::Key::Enter)]);
    assert_eq!(inputs, vec![Input::Next]);
}

#[test]
fn enter_in_a_separate_text_entry_is_not_hijacked_by_the_fill_in_focus() {
    let course = Course::from_json(
        &json!({
            "schema_version": 1,
            "id": "focus-note",
            "title": "Number and note",
            "variables": [{ "name": "note_text", "value": "" }],
            "scenes": [{ "id": "sc", "title": "Scene", "slides": [{
                "id": "s1",
                "title": "Number and note",
                "objects": [{
                    "id": "note",
                    "kind": { "type": "text_entry", "variable": "note_text", "multiline": true },
                    "frame": { "x": 0.0, "y": 0.0, "w": 200.0, "h": 80.0 }
                }],
                "question": {
                    "kind": "numeric",
                    "prompt": "How many?",
                    "choices": [],
                    "numeric_answers": [{ "condition": "equal_to", "value": 42 }]
                }
            }] }]
        })
        .to_string(),
    )
    .expect("valid course");
    let player = player(&course);
    let ctx = egui::Context::default();
    let mut focus = FocusManager::new();
    // Keyboard focus sits on the question field (its default), then the
    // learner clicks into the separate note entry instead.
    focus_on(&ctx, &mut focus, &player, FocusTarget::FillIn);
    let _ = update(
        &ctx,
        &mut focus,
        &player,
        vec![egui::Event::PointerButton {
            pos: egui::pos2(10.0, 10.0),
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    assert_eq!(focus.focused(), Some(&FocusTarget::FillIn));
    assert!(
        !focus.keyboard_mode(),
        "the pointer click ends keyboard mode"
    );
    ctx.memory_mut(|m| m.request_focus(input_text_id("note")));
    let mut dummy = String::new();
    let mut drawer = false;
    let full = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(800.0, 450.0),
            )),
            ..Default::default()
        },
        |ui| {
            let _ = focus.update(ui, &player, true, false, &mut drawer, None);
            let _ = egui::TextEdit::multiline(&mut dummy)
                .id(input_text_id("note"))
                .show(ui);
        },
    );
    full.drop_without_applying_deltas();
    assert!(ctx.text_edit_focused(), "the note entry holds egui focus");

    // Enter belongs to the note entry: no submit, and not consumed.
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(800.0, 450.0),
        )),
        events: vec![real_key(egui::Key::Enter)],
        ..Default::default()
    };
    let mut enter_left = false;
    let full = ctx.run_ui(raw, |ui| {
        let inputs = focus.update(ui, &player, true, false, &mut drawer, None);
        assert!(inputs.is_empty(), "Enter must not submit: {inputs:?}");
        enter_left = ui.input(|i| i.key_pressed(egui::Key::Enter));
    });
    full.drop_without_applying_deltas();
    assert!(
        enter_left,
        "Enter was swallowed before the note entry saw it"
    );
}

#[test]
fn enter_in_a_numeric_field_ignores_a_submit_trigger_on_a_hidden_layer() {
    let course = course(json!([{
        "id": "s1",
        "title": "Number",
        "objects": [button("btn-open")],
        "question": {
            "kind": "numeric",
            "prompt": "How many?",
            "choices": [],
            "numeric_answers": [{ "condition": "equal_to", "value": 42 }]
        },
        "layers": [{
            "id": "l-submit",
            "name": "Submit layer",
            "objects": [button("btn-layer-submit")],
            "triggers": [{
                "action": { "action": "submit_question" },
                "when": { "event": "click", "object": "btn-layer-submit" }
            }]
        }],
        "triggers": [{
            "action": { "action": "show_layer", "layer": "l-submit" },
            "when": { "event": "click", "object": "btn-open" }
        }]
    }]));
    let mut player = player(&course);
    let ctx = egui::Context::default();
    let mut focus = FocusManager::new();
    focus_on(&ctx, &mut focus, &player, FocusTarget::FillIn);

    // The layer is hidden: its submit button cannot be pressed, so Enter
    // falls back to submitting the question directly.
    let inputs = update(&ctx, &mut focus, &player, vec![real_key(egui::Key::Enter)]);
    assert_eq!(
        inputs,
        vec![Input::Submit],
        "a hidden layer's submit trigger is not pressed"
    );

    // Once the layer shows, the same Enter presses its submit button.
    player.handle(&Input::Click {
        object: "btn-open".into(),
    });
    assert!(
        player
            .state()
            .visible_layers
            .contains(&"l-submit".to_owned())
    );
    // Showing the layer moves keyboard focus to its first item; put focus
    // back in the numeric field (a settle frame also absorbs the hover
    // bookkeeping showing the layer caused).
    focus_on(&ctx, &mut focus, &player, FocusTarget::FillIn);
    let inputs = update(&ctx, &mut focus, &player, vec![real_key(egui::Key::Enter)]);
    assert_eq!(
        inputs,
        vec![Input::Click {
            object: "btn-layer-submit".into()
        }],
        "a visible layer's submit trigger is pressed"
    );
}

#[test]
fn enter_on_a_text_entry_stays_with_whichever_field_holds_the_text() {
    let course = input_course(
        json!({ "type": "text_entry", "variable": "t" }),
        json!({ "name": "t", "value": "old" }),
    );
    let player = player(&course);
    let ctx = egui::Context::default();
    let mut focus = FocusManager::new();
    let target = FocusTarget::Object("input".into());
    focus_on(&ctx, &mut focus, &player, target);

    // The live text box owns the text: Enter must still reach it.
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(800.0, 450.0),
        )),
        events: vec![real_key(egui::Key::Enter)],
        ..Default::default()
    };
    let mut drawer = false;
    let mut enter_left = false;
    let full = ctx.run_ui(raw, |ui| {
        let inputs = focus.update(ui, &player, true, false, &mut drawer, None);
        assert!(inputs.is_empty(), "{inputs:?}");
        enter_left = ui.input(|i| i.key_pressed(egui::Key::Enter));
    });
    full.drop_without_applying_deltas();
    assert!(enter_left, "Enter was swallowed before the text box saw it");

    // The screen-reader field filled the buffer: Enter commits it.
    focus.external(ExternalFocus::Text("new".into()));
    let _ = update(&ctx, &mut focus, &player, Vec::new());
    let inputs = update(&ctx, &mut focus, &player, vec![real_key(egui::Key::Enter)]);
    assert_eq!(
        inputs,
        vec![Input::SetInputValue {
            object: "input".into(),
            value: coursecraft_course::Value::Text("new".into()),
        }]
    );
}

fn lightbox_course() -> Course {
    course(json!([{
        "id": "base",
        "title": "Base",
        "objects": [
            { "id": "open", "kind": { "type": "button", "label": "Open" }, "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 40.0 } }
        ],
        "triggers": [{
            "action": { "action": "lightbox_slide", "slide": "box" },
            "when": { "event": "click", "object": "open" }
        }]
    }, {
        "id": "box",
        "title": "Box",
        "objects": [
            { "id": "box-btn", "kind": { "type": "button", "label": "Box" }, "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 40.0 } }
        ]
    }]))
}

#[test]
fn lightbox_traps_focus_and_returns_it_to_the_opener() {
    let course = lightbox_course();
    let mut player = player(&course);
    let mut manager = FocusManager::new();
    manager.rebuild(&player, false, false, false);
    manager.focused = Some(FocusTarget::Object("open".into()));

    player.handle(&Input::Click {
        object: "open".into(),
    });
    manager.rebuild(&player, false, false, false);
    assert!(
        manager
            .list()
            .contains(&FocusTarget::Chrome(ChromeButton::CloseLightbox)),
        "close button is inside the trap"
    );
    assert!(
        !manager
            .list()
            .iter()
            .any(|target| matches!(target, FocusTarget::Chrome(other) if other != &ChromeButton::CloseLightbox)),
        "no chrome outside the box: {:?}",
        manager.list()
    );
    assert_eq!(
        manager.focused(),
        Some(&FocusTarget::Object("box-btn".into()))
    );

    player.handle(&Input::CloseLightbox);
    manager.rebuild(&player, false, false, false);
    assert_eq!(
        manager.focused(),
        Some(&FocusTarget::Object("open".into())),
        "focus returns to the object that opened the box"
    );
}

#[test]
fn a_lightbox_open_and_close_clears_a_keyboard_word_bank_pick() {
    let course = lightbox_course();
    let mut player = player(&course);
    let mut manager = FocusManager::new();
    manager.rebuild(&player, false, false, false);

    manager.word_bank_pick = Some(0);
    manager.word_bank_blank = Some(1);
    player.handle(&Input::Click {
        object: "open".into(),
    });
    manager.rebuild(&player, false, false, false);
    assert_eq!(manager.word_bank_pick(), None, "opening clears the pick");
    assert_eq!(manager.word_bank_blank, None, "opening clears the blank");

    manager.word_bank_pick = Some(2);
    manager.word_bank_blank = Some(0);
    player.handle(&Input::CloseLightbox);
    manager.rebuild(&player, false, false, false);
    assert_eq!(manager.word_bank_pick(), None, "closing clears the pick");
    assert_eq!(manager.word_bank_blank, None, "closing clears the blank");
}

fn question_slide(id: &str) -> Value {
    json!({
        "id": id,
        "title": id,
        "question": {
            "kind": "multiple_choice",
            "prompt": "Pick one",
            "choices": [
                { "id": "a", "text": "A" },
                { "id": "b", "text": "B", "correct": true }
            ],
            "attempts": 1
        },
        "triggers": [{
            "action": { "action": "submit_question" },
            "when": { "event": "submit" }
        }]
    })
}

#[test]
fn draw_outline_and_navigation_use_the_drawn_play_order() {
    let bank_slides: Vec<Value> = (1..=5).map(|i| question_slide(&format!("bq{i}"))).collect();
    let text = json!({
        "schema_version": 1,
        "id": "draw-focus",
        "title": "Draw Focus",
        "scenes": [{ "id": "sc", "title": "Scene", "slides": [
            { "id": "s-intro", "title": "Intro" },
            { "id": "s-draw", "title": "Draw", "draw": { "bank": "bank1", "count": 2 } },
            { "id": "s-end", "title": "End" }
        ]}],
        "banks": [{ "id": "bank1", "title": "Bank One", "slides": bank_slides }]
    })
    .to_string();
    let course = Course::from_json(&text).expect("valid course");
    let mut player = player(&course);
    let ids: Vec<String> = player.play_order().iter().map(|s| s.id.clone()).collect();
    assert_eq!(ids.len(), 4, "intro + 2 drawn + end: {ids:?}");
    assert_eq!(ids[0], "s-intro");
    assert_eq!(ids[3], "s-end");
    assert!(ids.iter().all(|id| id != "s-draw"));

    // The outline drawer lists the drawn questions, not the draw slide.
    let list = build_list(&player, true, true, true);
    let rows: Vec<String> = list
        .iter()
        .filter_map(|target| match target {
            FocusTarget::Chrome(ChromeButton::DrawerRow(id)) => Some(id.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(rows, ids);

    // Next goes through the drawn questions and stops at the drawn total.
    player.handle(&Input::Next);
    assert_eq!(player.current_slide().unwrap().id, ids[1]);
    let list = build_list(&player, true, false, false);
    assert!(
        list.iter()
            .any(|target| matches!(target, FocusTarget::Chrome(ChromeButton::Next))),
        "next is available on the first drawn question: {list:?}"
    );
    player.handle(&Input::Next);
    assert_eq!(player.current_slide().unwrap().id, ids[2]);
    player.handle(&Input::Next);
    assert_eq!(player.current_slide().unwrap().id, "s-end");
    let list = build_list(&player, true, false, false);
    assert!(
        !list
            .iter()
            .any(|target| matches!(target, FocusTarget::Chrome(ChromeButton::Next))),
        "next is gone on the last slide: {list:?}"
    );
}

#[test]
fn m31_11_clamp_point_handles_inverted_rect_and_nan() {
    let _ = super::clamp_point(egui::Rect::NOTHING, 10.0, 20.0);
    let inverted = egui::Rect::from_min_max(egui::pos2(100.0, 100.0), egui::pos2(10.0, 20.0));
    let (x, y) = super::clamp_point(inverted, 50.0, 50.0);
    assert!(x.is_finite() && y.is_finite());
    let _ = super::clamp_point(egui::Rect::NOTHING, f32::NAN, f32::INFINITY);
}

#[test]
fn gb_08_interactive_group_tab_activate_and_union_focus_ring() {
    let course = course(json!([{
        "id": "s1",
        "title": "Grouped Button Focus",
        "groups": [{
            "id": "g-btn",
            "name": "Next Card",
            "interactive": true
        }],
        "objects": [
            {
                "id": "btn-before",
                "kind": { "type": "button", "label": "Before" },
                "frame": { "x": 20.0, "y": 20.0, "w": 80.0, "h": 40.0 }
            },
            {
                "id": "m-bg",
                "group": "g-btn",
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#224488" },
                "frame": { "x": 100.0, "y": 100.0, "w": 120.0, "h": 60.0 },
                "states": [{
                    "name": "hover",
                    "fill": "#11AA22",
                    "extras": [{
                        "id": "extra-badge",
                        "frame": { "x": -50.0, "y": -50.0, "w": 300.0, "h": 300.0 },
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" }
                    }]
                }]
            },
            {
                "id": "m-icon",
                "group": "g-btn",
                "kind": { "type": "shape", "shape": "ellipse", "fill": "#FFFFFF" },
                "frame": { "x": 240.0, "y": 110.0, "w": 40.0, "h": 40.0 }
            },
            {
                "id": "m-label",
                "group": "g-btn",
                "kind": { "type": "text", "text": "Continue" },
                "frame": { "x": 120.0, "y": 170.0, "w": 140.0, "h": 30.0 }
            },
            {
                "id": "btn-after",
                "kind": { "type": "button", "label": "After" },
                "frame": { "x": 400.0, "y": 20.0, "w": 80.0, "h": 40.0 }
            }
        ]
    }]));
    let player = player(&course);

    // Focus list visits g-btn ONCE and never visits individual members.
    let list = build_list(&player, false, false, false);
    assert_eq!(
        list,
        with_transport(objects(&["btn-before", "g-btn", "btn-after"]))
    );
    for member in ["m-bg", "m-icon", "m-label"] {
        assert!(!list.contains(&FocusTarget::Object(member.to_owned())));
    }

    let ctx = egui::Context::default();
    let mut focus = FocusManager::new();

    // First Tab reveals the ring on btn-before; second Tab moves to g-btn.
    let _ = update(&ctx, &mut focus, &player, vec![real_key(egui::Key::Tab)]);
    assert_eq!(
        focus.focused(),
        Some(&FocusTarget::Object("btn-before".into()))
    );

    let hover_inputs = update(&ctx, &mut focus, &player, vec![real_key(egui::Key::Tab)]);
    assert_eq!(focus.focused(), Some(&FocusTarget::Object("g-btn".into())));
    assert_eq!(focus.hovered_object(), Some("g-btn"));
    assert!(
        hover_inputs.contains(&Input::HoverStart {
            object: "g-btn".into()
        }),
        "tabbing onto interactive group must start keyboard hover: {hover_inputs:?}"
    );

    // Enter emits Click { object: "g-btn" } once.
    let enter_inputs = update(&ctx, &mut focus, &player, vec![real_key(egui::Key::Enter)]);
    assert_eq!(
        enter_inputs,
        vec![Input::Click {
            object: "g-btn".into()
        }]
    );

    // Space emits Click { object: "g-btn" } once.
    let space_inputs = update(&ctx, &mut focus, &player, vec![real_key(egui::Key::Space)]);
    assert_eq!(
        space_inputs,
        vec![Input::Click {
            object: "g-btn".into()
        }]
    );

    // Painting with keyboard hover active (which includes the oversized state extra on m-bg)
    // must draw the ring over the union of all PRIMARY members only: (100, 100) to (280, 200).
    let items = crate::compose::compose_with_pointer(&player, Some("g-btn"), None);
    let screen = egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(course.slide_size.w as f32, course.slide_size.h as f32),
    );
    let transform = crate::layout::SlideTransform::fit(screen, course.slide_size).expect("fit");
    let raw = egui::RawInput {
        screen_rect: Some(screen),
        ..Default::default()
    };
    let full = ctx.run_ui(raw, |ui| {
        focus.paint(ui, &player, &items, Some(&transform));
    });
    full.drop_without_applying_deltas();

    let ring = focus.ring_rect().expect("union focus ring painted");
    let expected = transform.to_screen_rect(egui::Rect::from_min_max(
        egui::pos2(100.0, 100.0),
        egui::pos2(280.0, 200.0),
    ));
    assert!(
        (ring.min.x - expected.min.x).abs() < 0.5
            && (ring.min.y - expected.min.y).abs() < 0.5
            && (ring.max.x - expected.max.x).abs() < 0.5
            && (ring.max.y - expected.max.y).abs() < 0.5,
        "expected union ring {expected:?}, got {ring:?}"
    );
    assert!(
        ring.width() > 140.0,
        "union ring must be wider than any single member"
    );
    assert!(
        ring.height() > 60.0,
        "union ring must be taller than any single member"
    );

    // Next Tab moves straight to btn-after (never stops on members).
    let _ = update(&ctx, &mut focus, &player, vec![real_key(egui::Key::Tab)]);
    assert_eq!(
        focus.focused(),
        Some(&FocusTarget::Object("btn-after".into()))
    );
}

#[test]
fn focus_order_candidates_match_the_player_focus_list() {
    let mut late = button("late");
    late["focus_order"] = json!(1);
    let mut early = button("early");
    early["focus_order"] = json!(1);
    let mut decorative = button("deco");
    decorative["decorative"] = json!(true);
    let c = course(json!([{
        "id": "s1",
        "title": "S",
        "objects": [button("a"), late, button("b"), decorative, early]
    }]));
    let slide = c.slide("s1").expect("slide");
    let got: Vec<String> = focus_order_candidates(slide)
        .into_iter()
        .map(|candidate| candidate.id)
        .collect();
    assert_eq!(got, ["late", "early", "a", "b"]);
    let list = build_list(&player(&c), false, false, false);
    let from_player: Vec<String> = list
        .into_iter()
        .filter_map(|target| match target {
            FocusTarget::Object(id) => Some(id),
            _ => None,
        })
        .collect();
    assert_eq!(got, from_player);
}

#[test]
fn focus_order_candidates_list_layers_after_the_base_and_skip_plain_shapes() {
    let c = course(json!([{
        "id": "s1",
        "title": "S",
        "objects": [
            button("base"),
            {
                "id": "plain",
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#000000" },
                "frame": { "x": 0.0, "y": 0.0, "w": 10.0, "h": 10.0 }
            }
        ],
        "layers": [{ "id": "l1", "name": "L", "objects": [button("inlayer")] }]
    }]));
    let slide = c.slide("s1").expect("slide");
    let got = focus_order_candidates(slide);
    assert_eq!(got.len(), 2);
    assert_eq!(got[0].id, "base");
    assert_eq!(got[0].layer, None);
    assert_eq!(got[1].id, "inlayer");
    assert_eq!(got[1].layer.as_deref(), Some("l1"));
}

// ---- Neon accessibility verification (N117, N118) ----

fn slide_with_one_text(runs: Value) -> Course {
    course(json!([{
        "id": "s1",
        "title": "S",
        "objects": [{
            "id": "txt",
            "kind": { "type": "text", "text": "x", "runs": runs },
            "frame": { "x": 10.0, "y": 10.0, "w": 120.0, "h": 300.0 }
        }]
    }]))
}

#[test]
fn n117_focus_ring_wraps_the_parent_not_its_state_badge() {
    let c = course(json!([{
        "id": "s1",
        "title": "S",
        "objects": [{
            "id": "btn",
            "initial_state": "done",
            "kind": { "type": "button", "label": "Go" },
            "frame": { "x": 100.0, "y": 200.0, "w": 160.0, "h": 48.0 },
            "states": [{ "name": "done", "extras": [{
                "id": "badge",
                "frame": { "x": 144.0, "y": -8.0, "w": 24.0, "h": 24.0 },
                "kind": { "type": "shape", "shape": "ellipse", "fill": "#22C55E" }
            }] }]
        }]
    }]));
    let player = player(&c);
    let items = crate::compose::compose(&player);
    assert!(items.iter().any(|i| i.is_state_extra), "badge is composed");
    let rect =
        super::target_rect(&player, &FocusTarget::Object("btn".into()), &items).expect("ring rect");
    assert!(
        rect.width() > 100.0,
        "ring must wrap the button, not the 24px badge: {rect:?}"
    );
}

#[test]
fn n117_second_link_ring_skips_the_lines_of_a_wrapped_first_link() {
    let long = "alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu nu xi ";
    let c = slide_with_one_text(json!([
        { "text": long, "link": { "type": "url", "url": "https://a.invalid" } },
        { "text": "second", "link": { "type": "url", "url": "https://b.invalid" } }
    ]));
    let player = player(&c);
    let ctx = egui::Context::default();
    crate::install_fonts(&ctx);
    let mut items = crate::compose::compose(&player);
    let full = ctx.run_ui(egui::RawInput::default(), |_ui| {
        crate::text_layout::fill_item_links(&ctx, &mut items);
    });
    full.drop_without_applying_deltas();
    let link = |index: usize| FocusTarget::Link {
        object: "txt".into(),
        index,
        link: coursecraft_course::Link::Url { url: String::new() },
    };
    let first = super::target_rect(&player, &link(0), &items).expect("first link");
    let second = super::target_rect(&player, &link(1), &items).expect("second link");
    assert!(
        first.height() > second.height() * 1.5,
        "link 0 wraps over several lines, link 1 is one line: {first:?} {second:?}"
    );
    assert!(second.min.y >= first.min.y, "{first:?} {second:?}");
}

fn press(
    ctx: &egui::Context,
    focus: &mut FocusManager,
    player: &Player<'_>,
    key: egui::Key,
) -> Vec<Input> {
    update(ctx, focus, player, vec![real_key(key)])
}

#[test]
fn n118_space_reaches_key_triggers_when_nothing_is_focusable() {
    let c = course(json!([{ "id": "s1", "title": "S", "objects": [] }]));
    let player = player(&c);
    let ctx = egui::Context::default();
    let mut focus = FocusManager::new();
    focus.set_chrome_visibility(super::ChromeVisibility::none());
    let first = press(&ctx, &mut focus, &player, egui::Key::Space);
    assert!(
        first.contains(&Input::KeyPressed {
            key: "space".into()
        }),
        "first Space was swallowed: {first:?}"
    );
    let second = press(&ctx, &mut focus, &player, egui::Key::Space);
    assert!(
        second.contains(&Input::KeyPressed {
            key: "space".into()
        }),
        "second Space was swallowed: {second:?}"
    );
}

#[test]
fn n118_slide_key_triggers_do_not_fire_behind_the_open_drawer() {
    let c = course(json!([{ "id": "s1", "title": "S", "objects": [button("b")] }]));
    let player = player(&c);
    let ctx = egui::Context::default();
    let mut focus = FocusManager::new();
    let mut drawer = true;
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(800.0, 450.0),
        )),
        events: vec![real_key(egui::Key::A)],
        ..Default::default()
    };
    let mut inputs = Vec::new();
    let full = ctx.run_ui(raw, |ui| {
        inputs = focus.update(ui, &player, true, true, &mut drawer, None);
    });
    full.drop_without_applying_deltas();
    assert!(
        !inputs.contains(&Input::KeyPressed { key: "a".into() }),
        "key trigger fired behind the modal drawer: {inputs:?}"
    );
}

#[test]
fn m53_b48_focus_manager_paint_wraps_parent_not_state_extra() {
    let c = course(json!([{
        "id": "s1",
        "title": "S",
        "objects": [{
            "id": "btn",
            "kind": { "type": "button", "label": "Click" },
            "frame": { "x": 100, "y": 100, "w": 200, "h": 80 },
            "states": [{
                "name": "Selected",
                "extras": [{
                    "id": "badge",
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#00FF00" },
                    "frame": { "x": 10, "y": 10, "w": 20, "h": 20 }
                }]
            }],
            "initial_state": "Selected"
        }]
    }]));
    let player = player(&c);
    let items = crate::compose::compose(&player);
    assert!(
        items.iter().any(|it| it.is_state_extra),
        "expected a state extra item after the parent"
    );

    let ctx = egui::Context::default();
    let mut focus = FocusManager::new();
    focus.set_chrome_visibility(super::ChromeVisibility::none());
    let _ = press(&ctx, &mut focus, &player, egui::Key::Tab);
    assert_eq!(focus.focused(), Some(&FocusTarget::Object("btn".into())));

    let transform = crate::SlideTransform::fit(
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 720.0)),
        c.slide_size,
    )
    .expect("transform");
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(1280.0, 720.0),
        )),
        ..Default::default()
    };
    ctx.run_ui(raw, |ui| {
        focus.paint(ui, &player, &items, Some(&transform));
    })
    .drop_without_applying_deltas();

    let ring = focus.ring_rect().expect("focus ring should be recorded");
    assert!(
        (ring.width() - 200.0).abs() < 2.0 && (ring.height() - 80.0).abs() < 2.0,
        "focus ring must wrap parent (200x80), not state extra (20x20): got {ring:?}"
    );
}

#[test]
fn m55b_b39_4_escape_not_consumed_after_open_marker_layer_hides() {
    let c = course(json!([{
        "id": "s1",
        "title": "S",
        "objects": [],
        "layers": [{
            "id": "l1",
            "name": "L1",
            "objects": [{
                "id": "m1",
                "kind": { "type": "marker", "title": "M", "body": "Body" },
                "frame": { "x": 200, "y": 100, "w": 32, "h": 32 }
            }]
        }],
        "triggers": [
            {
                "action": { "action": "show_layer", "layer": "l1" },
                "when": { "event": "key_pressed", "key": "1" }
            },
            {
                "action": { "action": "hide_layer", "layer": "l1" },
                "when": { "event": "key_pressed", "key": "2" }
            },
            {
                "action": { "action": "show_layer", "layer": "l1" },
                "when": { "event": "key_pressed", "key": "escape" }
            }
        ]
    }]));
    let mut player = player(&c);
    player.handle(&Input::KeyPressed { key: "1".into() });
    player.handle(&Input::MarkerToggled {
        object: "m1".into(),
    });
    assert_eq!(player.marker_open(), Some("m1"));

    player.handle(&Input::KeyPressed { key: "2".into() });
    assert_eq!(player.marker_open(), None);

    let ctx = egui::Context::default();
    let mut focus = FocusManager::new();
    focus.set_chrome_visibility(super::ChromeVisibility::none());
    let inputs = press(&ctx, &mut focus, &player, egui::Key::Escape);
    assert!(
        !inputs.contains(&Input::MarkersClosed),
        "stale marker must not emit MarkersClosed: {inputs:?}"
    );
    assert!(
        inputs.contains(&Input::KeyPressed {
            key: "escape".into()
        }),
        "Escape must not be consumed by stale marker: {inputs:?}"
    );
}

#[test]
fn m55b_b39_5_state_and_path_links_reachable_by_tab_with_focus_rect() {
    let c = course(json!([{
        "id": "s1",
        "title": "S",
        "objects": [
            {
                "id": "txt1",
                "kind": { "type": "text", "text": "Plain" },
                "frame": { "x": 100, "y": 100, "w": 220, "h": 40 },
                "states": [{
                    "name": "linked",
                    "runs": [{
                        "text": "State link",
                        "link": { "type": "url", "url": "https://example.com/state" }
                    }]
                }],
                "initial_state": "linked"
            },
            {
                "id": "p1",
                "kind": {
                    "type": "path",
                    "points": [{ "x": 0.0, "y": 0.0 }, { "x": 1.0, "y": 1.0 }],
                    "outline": { "color": "#000000", "width": 2.0, "dash": "solid" },
                    "text": {
                        "text": "Path link",
                        "runs": [{
                            "text": "Path link",
                            "link": { "type": "url", "url": "https://example.com/path" }
                        }]
                    }
                },
                "frame": { "x": 100, "y": 180, "w": 220, "h": 60 }
            }
        ]
    }]));
    let player = player(&c);
    let mut items = crate::compose::compose(&player);
    let ctx = egui::Context::default();
    crate::install_fonts(&ctx);
    ctx.run_ui(egui::RawInput::default(), |_ui| {
        crate::text_layout::fill_item_links(&ctx, &mut items);
    })
    .drop_without_applying_deltas();

    let targets = build_list(&player, false, false, false);
    assert!(targets.contains(&FocusTarget::Link {
        object: "txt1".into(),
        index: 0,
        link: coursecraft_course::Link::Url {
            url: "https://example.com/state".into()
        }
    }));
    assert!(targets.contains(&FocusTarget::Link {
        object: "p1".into(),
        index: 0,
        link: coursecraft_course::Link::Url {
            url: "https://example.com/path".into()
        }
    }));

    let txt_item = items
        .iter()
        .find(|it| matches!(it.visual, crate::compose::Visual::Text { .. }) && !it.is_state_extra)
        .expect("txt1 item");
    assert!(
        crate::compose::link_group_rect(txt_item, 0).is_some(),
        "state-overridden text link must have a focus rect"
    );

    let path_item = items
        .iter()
        .find(|it| matches!(it.visual, crate::compose::Visual::Path(_)) && !it.is_state_extra)
        .expect("p1 item");
    assert!(
        crate::compose::link_group_rect(path_item, 0).is_some(),
        "path text link must have a focus rect"
    );
}

#[test]
fn m55b_b39_5_state_extra_link_does_not_add_focus_stop_or_access_node() {
    let c = course(json!([{
        "id": "s1",
        "title": "S",
        "objects": [{
            "id": "shp1",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#EEEEEE" },
            "frame": { "x": 100, "y": 100, "w": 220, "h": 80 },
            "states": [{
                "name": "Selected",
                "extras": [{
                    "id": "extra_txt",
                    "kind": {
                        "type": "text",
                        "text": "Extra link",
                        "runs": [{
                            "text": "Extra link",
                            "link": { "type": "url", "url": "https://example.com/extra" }
                        }]
                    },
                    "frame": { "x": 10, "y": 10, "w": 180, "h": 30 }
                }]
            }],
            "initial_state": "Selected"
        }]
    }]));
    let player = player(&c);
    assert!(
        player.object_links("shp1").is_empty(),
        "state extra links must not appear in player.object_links"
    );

    let mut items = crate::compose::compose(&player);
    let ctx = egui::Context::default();
    crate::install_fonts(&ctx);
    ctx.run_ui(egui::RawInput::default(), |_ui| {
        crate::text_layout::fill_item_links(&ctx, &mut items);
    })
    .drop_without_applying_deltas();

    let targets = build_list(&player, false, false, false);
    assert!(
        !targets
            .iter()
            .any(|t| matches!(t, FocusTarget::Link { .. })),
        "state extra link must not create a FocusTarget::Link: {targets:?}"
    );

    let frame = crate::PlayerFrame::new();
    let tree = crate::access::build_access_tree(&player, &frame, &items, false, false);
    assert!(
        !tree
            .nodes
            .iter()
            .any(|n| matches!(n.role, crate::access::AccessRole::Link)),
        "state extra link must not create an AccessRole::Link node"
    );
}

#[test]
fn m67_s5_hotspot_choices_single_and_multi_marker_activate_and_limit_announcement() {
    // 1) markers == 1: labelled regions expose HotspotChoice and move the single marker.
    let single_course = course(json!([{
        "id": "s1",
        "title": "Hotspot",
        "objects": [
            {
                "id": "img",
                "kind": { "type": "image", "src": "a.png", "alt": "Diagram" },
                "frame": { "x": 0.0, "y": 0.0, "w": 500.0, "h": 400.0 }
            },
            {
                "id": "btn-review",
                "kind": { "type": "button", "label": "Review" },
                "frame": { "x": 0.0, "y": 420.0, "w": 100.0, "h": 40.0 }
            }
        ],
        "question": {
            "kind": "hotspot",
            "prompt": "Pick a region",
            "choices": [],
            "hotspot_image": "img",
            "markers": 1,
            "attempts": 1,
            "regions": [
                { "id": "r1", "shape": "rect", "x": 20.0, "y": 20.0, "w": 100.0, "h": 100.0, "correct": true, "label": "Left" },
                { "id": "r2", "shape": "rect", "x": 60.0, "y": 20.0, "w": 100.0, "h": 100.0, "correct": false, "label": "Right" }
            ]
        },
        "triggers": [
            { "action": { "action": "submit_question" }, "when": { "event": "submit" } },
            { "action": { "action": "review_quiz" }, "when": { "event": "click", "object": "btn-review" } }
        ]
    }]));
    let mut p = player(&single_course);
    let mut focus = FocusManager::new();
    let mut drawer = false;
    focus.rebuild(&p, false, false, false);
    assert!(
        focus
            .list()
            .contains(&FocusTarget::HotspotChoice("r1".into()))
    );
    assert!(
        focus
            .list()
            .contains(&FocusTarget::HotspotChoice("r2".into()))
    );
    assert!(!focus.list().contains(&FocusTarget::Hotspot));

    // Activating r1 then r2 replaces the single marker and moves it into r2.
    focus.external(ExternalFocus::Activated(FocusTarget::HotspotChoice(
        "r1".into(),
    )));
    let mut emitted = Vec::new();
    focus.process_external(&p, &mut drawer, &mut emitted);
    assert_eq!(emitted.len(), 1);
    assert!(matches!(emitted[0], Input::HotspotClicked { .. }));
    p.handle(&emitted[0]);

    focus.external(ExternalFocus::Activated(FocusTarget::HotspotChoice(
        "r2".into(),
    )));
    emitted.clear();
    focus.process_external(&p, &mut drawer, &mut emitted);
    assert_eq!(emitted.len(), 1);
    assert!(matches!(emitted[0], Input::HotspotClicked { .. }));
    p.handle(&emitted[0]);
    assert_eq!(p.state().hotspot_markers.len(), 1);
    let moved = p.state().hotspot_markers[0];
    let q = p.current_slide().unwrap().question.as_ref().unwrap();
    assert!(q.regions[1].contains_point(moved.0, moved.1));
    assert!(!q.regions[0].contains_point(moved.0, moved.1));

    // Locked drops choices; review mode restores choices but blocks activation.
    p.handle(&Input::Submit);
    assert!(p.question_locked());
    focus.rebuild(&p, false, false, false);
    assert!(
        !focus
            .list()
            .iter()
            .any(|t| matches!(t, FocusTarget::HotspotChoice(_)))
    );

    p.handle(&Input::Click {
        object: "btn-review".into(),
    });
    assert!(p.is_reviewing());
    focus.rebuild(&p, false, false, false);
    assert!(
        focus
            .list()
            .contains(&FocusTarget::HotspotChoice("r1".into()))
    );
    focus.external(ExternalFocus::Activated(FocusTarget::HotspotChoice(
        "r1".into(),
    )));
    emitted.clear();
    focus.process_external(&p, &mut drawer, &mut emitted);
    assert!(
        emitted.is_empty(),
        "review mode must block HotspotChoice activation"
    );

    // 2) markers > 1: check, uncheck via HotspotMarkerRemoved, and announce markerLimit at cap.
    let multi_course = course(json!([{
        "id": "s1",
        "title": "Multi Hotspot",
        "objects": [{
            "id": "img",
            "kind": { "type": "image", "src": "a.png", "alt": "Diagram" },
            "frame": { "x": 0.0, "y": 0.0, "w": 500.0, "h": 400.0 }
        }],
        "question": {
            "kind": "hotspot",
            "prompt": "Pick 2",
            "choices": [],
            "hotspot_image": "img",
            "markers": 2,
            "regions": [
                { "id": "a", "shape": "rect", "x": 20.0, "y": 20.0, "w": 80.0, "h": 80.0, "correct": true, "label": "A" },
                { "id": "b", "shape": "rect", "x": 140.0, "y": 20.0, "w": 80.0, "h": 80.0, "correct": true, "label": "B" },
                { "id": "c", "shape": "rect", "x": 260.0, "y": 20.0, "w": 80.0, "h": 80.0, "correct": false, "label": "C" }
            ]
        }
    }]));
    let mut p = player(&multi_course);
    let mut focus = FocusManager::new();
    focus.rebuild(&p, false, false, false);

    for id in ["a", "b"] {
        focus.external(ExternalFocus::Activated(FocusTarget::HotspotChoice(
            id.into(),
        )));
        emitted.clear();
        focus.process_external(&p, &mut drawer, &mut emitted);
        assert_eq!(emitted.len(), 1);
        p.handle(&emitted[0]);
    }
    assert_eq!(p.state().hotspot_markers.len(), 2);

    // Third region at cap does not emit Input and queues markerLimit announcement.
    focus.external(ExternalFocus::Activated(FocusTarget::HotspotChoice(
        "c".into(),
    )));
    emitted.clear();
    focus.process_external(&p, &mut drawer, &mut emitted);
    assert!(emitted.is_empty());
    assert_eq!(
        focus.take_announcement().as_deref(),
        Some("You can mark 2 areas. Uncheck one first.")
    );
    assert!(focus.take_announcement().is_none());

    // Activating an already-marked region emits HotspotMarkerRemoved.
    focus.external(ExternalFocus::Activated(FocusTarget::HotspotChoice(
        "a".into(),
    )));
    emitted.clear();
    focus.process_external(&p, &mut drawer, &mut emitted);
    assert_eq!(emitted, vec![Input::HotspotMarkerRemoved { index: 0 }]);
}

#[test]
fn m67_s5_hotspot_choice_point_avoids_overlap_and_image_edge() {
    let c = course(json!([{
        "id": "s1",
        "title": "Overlap",
        "objects": [{
            "id": "img",
            "kind": { "type": "image", "src": "a.png", "alt": "Diagram" },
            "frame": { "x": 0.0, "y": 0.0, "w": 500.0, "h": 400.0 }
        }],
        "question": {
            "kind": "hotspot",
            "prompt": "Pick",
            "choices": [],
            "hotspot_image": "img",
            "markers": 1,
            "regions": [
                { "id": "r1", "shape": "rect", "x": 20.0, "y": 20.0, "w": 100.0, "h": 100.0, "correct": true, "label": "Left" },
                { "id": "r2", "shape": "rect", "x": 60.0, "y": 20.0, "w": 100.0, "h": 100.0, "correct": false, "label": "Right" },
                { "id": "r3", "shape": "rect", "x": 460.0, "y": 20.0, "w": 100.0, "h": 100.0, "correct": false, "label": "Edge" }
            ]
        }
    }]));
    let p = player(&c);
    let q = p.current_slide().unwrap().question.as_ref().unwrap();
    let (r1, r2, r3) = (&q.regions[0], &q.regions[1], &q.regions[2]);
    // r2 covers r1's centre (70, 70), so the inset grid must find an interior
    // point of r1 outside r2.
    assert!(r2.contains_point(r1.center().0, r1.center().1));
    let pt = super::hotspot_choice_point(&p, q, r1).expect("point for r1");
    assert!(r1.contains_point(pt.0, pt.1));
    assert!(!r2.contains_point(pt.0, pt.1));

    // r3's centre (510, 70) lies outside the 500px-wide image, so an in-image
    // inset point must be chosen.
    assert!(r3.center().0 > 500.0);
    let edge_pt = super::hotspot_choice_point(&p, q, r3).expect("point for r3");
    assert!(r3.contains_point(edge_pt.0, edge_pt.1));
    assert!(edge_pt.0 <= 500.0);
}

#[test]
fn m69_s8_radio_select_picks_the_exact_option() {
    let course = input_course(
        json!({ "type": "radio_group", "variable": "choice", "options": [
            { "label": "A", "value": "a" },
            { "label": "B", "value": "b" },
            { "label": "C", "value": "c" }
        ] }),
        json!({ "name": "choice", "value": "a" }),
    );
    let player = player(&course);
    let ctx = egui::Context::default();
    let mut focus = FocusManager::new();
    let mut drawer = false;
    let _ = update(&ctx, &mut focus, &player, Vec::new());
    focus.external(ExternalFocus::RadioSelect {
        object: "input".into(),
        value: "c".into(),
    });
    let mut emitted = Vec::new();
    focus.process_external(&player, &mut drawer, &mut emitted);
    assert_eq!(
        emitted,
        vec![Input::SetInputValue {
            object: "input".into(),
            value: coursecraft_course::Value::Text("c".into()),
        }]
    );
    assert_eq!(focus.focused(), Some(&FocusTarget::Object("input".into())));
    assert!(focus.keyboard_mode());
}

#[test]
fn m69_s8_radio_select_ignores_unknown_options_and_objects() {
    let course = input_course(
        json!({ "type": "radio_group", "variable": "choice", "options": [
            { "label": "A", "value": "a" },
            { "label": "B", "value": "b" }
        ] }),
        json!({ "name": "choice", "value": "a" }),
    );
    let player = player(&course);
    let ctx = egui::Context::default();
    let mut focus = FocusManager::new();
    let mut drawer = false;
    let _ = update(&ctx, &mut focus, &player, Vec::new());
    for (object, value) in [("input", "zzz"), ("missing", "a")] {
        focus.external(ExternalFocus::RadioSelect {
            object: object.into(),
            value: value.into(),
        });
    }
    let mut emitted = Vec::new();
    focus.process_external(&player, &mut drawer, &mut emitted);
    assert!(emitted.is_empty(), "{emitted:?}");
}

#[test]
fn hidden_and_disabled_drag_items_are_skipped_by_tab() {
    let drag_course = |state_a: &str, state_b: &str| {
        course(json!([{
            "id": "s1",
            "title": "Drag",
            "objects": [
                { "id": "a", "initial_state": state_a, "states": [{ "name": "disabled" }], "kind": { "type": "text", "text": "A" }, "frame": { "x": 0.0, "y": 0.0, "w": 10.0, "h": 10.0 } },
                { "id": "b", "initial_state": state_b, "states": [{ "name": "disabled" }], "kind": { "type": "text", "text": "B" }, "frame": { "x": 0.0, "y": 20.0, "w": 10.0, "h": 10.0 } },
                { "id": "target", "kind": { "type": "text", "text": "Fruit" }, "frame": { "x": 20.0, "y": 0.0, "w": 10.0, "h": 10.0 } }
            ],
            "question": {
                "kind": "drag_drop",
                "prompt": "Drag",
                "choices": [],
                "drag_items": [
                    { "item": "a", "target": "target" },
                    { "item": "b", "target": "target" }
                ],
                "drop_targets": ["target"],
                "one_per_target": false
            }
        }]))
    };
    let items = |course: &Course| {
        let player = player(course);
        let slide = player.current_slide().expect("slide");
        super::question_controls(&player, slide)
    };
    let both = drag_course("normal", "normal");
    assert_eq!(
        items(&both),
        vec![
            FocusTarget::DragItem("a".into()),
            FocusTarget::DragItem("b".into())
        ]
    );
    let one_hidden = drag_course("hidden", "normal");
    assert_eq!(items(&one_hidden), vec![FocusTarget::DragItem("b".into())]);
    let one_disabled = drag_course("normal", "disabled");
    assert_eq!(
        items(&one_disabled),
        vec![FocusTarget::DragItem("a".into())]
    );
}

#[test]
fn word_bank_keyboard_only_completion_places_words_and_clears() {
    let c = course(json!([{
        "id": "s1",
        "title": "Word bank",
        "objects": [button("btn-submit")],
        "question": {
            "kind": "word_bank",
            "prompt": "Fill in the blanks.",
            "choices": [],
            "word_bank_text": "The cat {sat} and the dog {ran}.",
            "word_bank_distractors": ["slept", "jumped"],
            "attempts": 1
        },
        "triggers": [{
            "action": { "action": "submit_question" },
            "when": { "event": "click", "object": "btn-submit" }
        }]
    }]));
    let mut player = player(&c);
    let ctx = egui::Context::default();
    let mut focus = FocusManager::new();

    // Focus order: blanks, then the bank words, then the submit button.
    let list = build_list(&player, false, false, false);
    let blanks: Vec<&FocusTarget> = list.iter().take(2).collect();
    assert_eq!(
        blanks,
        vec![
            &FocusTarget::WordBankBlank(0),
            &FocusTarget::WordBankBlank(1)
        ]
    );
    assert!(matches!(list.get(2), Some(FocusTarget::WordBankWord(_))));
    assert!(list.contains(&FocusTarget::Object("btn-submit".into())));

    let apply = |player: &mut Player<'_>, inputs: Vec<Input>| {
        for input in &inputs {
            player.handle(input);
        }
        inputs
    };

    // Focus blank 1, pick its word in the bank with arrows + Enter.
    focus_on(&ctx, &mut focus, &player, FocusTarget::WordBankBlank(0));
    assert!(press(&ctx, &mut focus, &player, egui::Key::Enter).is_empty());
    focus_on(&ctx, &mut focus, &player, FocusTarget::WordBankWord(0));
    let before = focus.focused().cloned();
    press(&ctx, &mut focus, &player, egui::Key::ArrowDown);
    assert_ne!(
        focus.focused(),
        before.as_ref(),
        "arrows move among the bank words"
    );
    focus_on(&ctx, &mut focus, &player, FocusTarget::WordBankWord(0));
    let raw = press(&ctx, &mut focus, &player, egui::Key::Enter);
    let inputs = apply(&mut player, raw);
    assert_eq!(
        inputs,
        vec![Input::WordBankPlaced {
            blank: 0,
            word: Some(0)
        }]
    );
    assert_eq!(player.word_bank_fill(0), Some(0));

    // Pick a word first, then activate the blank.
    focus_on(&ctx, &mut focus, &player, FocusTarget::WordBankWord(1));
    press(&ctx, &mut focus, &player, egui::Key::Space);
    focus_on(&ctx, &mut focus, &player, FocusTarget::WordBankBlank(1));
    let raw = press(&ctx, &mut focus, &player, egui::Key::Space);
    let inputs = apply(&mut player, raw);
    assert_eq!(
        inputs,
        vec![Input::WordBankPlaced {
            blank: 1,
            word: Some(1)
        }]
    );

    // Activating a filled blank returns its word to the bank.
    focus_on(&ctx, &mut focus, &player, FocusTarget::WordBankBlank(1));
    let raw = press(&ctx, &mut focus, &player, egui::Key::Enter);
    let inputs = apply(&mut player, raw);
    assert_eq!(
        inputs,
        vec![Input::WordBankPlaced {
            blank: 1,
            word: None
        }]
    );
    assert_eq!(player.word_bank_fill(1), None);
    focus_on(&ctx, &mut focus, &player, FocusTarget::WordBankBlank(1));
    press(&ctx, &mut focus, &player, egui::Key::Enter);
    focus_on(&ctx, &mut focus, &player, FocusTarget::WordBankWord(1));
    let raw = press(&ctx, &mut focus, &player, egui::Key::Enter);
    apply(&mut player, raw);
    assert_eq!(player.word_bank_fill(1), Some(1));

    let fx = player.handle(&Input::Click {
        object: "btn-submit".into(),
    });
    assert!(
        fx.iter().any(|e| matches!(
            e,
            coursecraft_logic::Effect::QuestionAnswered { correct: true, .. }
        )),
        "keyboard-only completion grades correct: {fx:?}"
    );
}
