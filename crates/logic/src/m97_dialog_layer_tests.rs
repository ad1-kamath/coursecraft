//! M97 T1: dialog layer runtime semantics (docs/spec/triggers.md).

use coursecraft_course::{Course, Value};
use serde_json::{Value as Json, json};

use crate::{Effect, Input, Player};

fn base_course(slides: Json) -> Course {
    let json = json!({
        "schema_version": 1,
        "id": "m97-t1",
        "title": "M97 T1",
        "variables": [
            { "name": "base_hits", "value": 0 },
            { "name": "base_hovers", "value": 0 },
            { "name": "std_hits", "value": 0 },
            { "name": "std_hovers", "value": 0 },
            { "name": "dlg_hits", "value": 0 },
            { "name": "dlg_hovers", "value": 0 },
            { "name": "base_text", "value": "" },
            { "name": "std_text", "value": "" },
            { "name": "dlg_text", "value": "" },
            { "name": "base_dropped", "value": 0 },
            { "name": "std_dropped", "value": 0 },
            { "name": "dlg_dropped", "value": 0 },
            { "name": "lower_hits", "value": 0 },
            { "name": "top_hits", "value": 0 },
            { "name": "submitted", "value": false },
            { "name": "timer_fired", "value": false },
            { "name": "flag", "value": false },
            { "name": "chain", "value": false }
        ],
        "resources": [{
            "id": "res",
            "title": "Help",
            "target": { "kind": "url", "url": "https://example.com/help" }
        }],
        "scenes": [{ "id": "sc", "title": "Scene", "slides": slides }]
    });
    Course::from_json(&json.to_string()).expect("valid course")
}

fn started(course: &Course) -> Player<'_> {
    let mut p = Player::new(course).expect("player");
    p.handle(&Input::Start);
    p
}

fn click(object: &str) -> Input {
    Input::Click {
        object: object.to_owned(),
    }
}

fn warned(effects: &[Effect]) -> bool {
    effects.iter().any(|e| matches!(e, Effect::Warning { .. }))
}

fn number(p: &Player<'_>, name: &str) -> f64 {
    match p.variable(name) {
        Some(Value::Number(n)) => *n,
        other => panic!("{name} is {other:?}"),
    }
}

fn text(p: &Player<'_>, name: &str) -> String {
    match p.variable(name) {
        Some(Value::Text(t)) => t.clone(),
        other => panic!("{name} is {other:?}"),
    }
}

fn flag(p: &Player<'_>, name: &str) -> bool {
    match p.variable(name) {
        Some(Value::Bool(b)) => *b,
        other => panic!("{name} is {other:?}"),
    }
}

fn button(id: &str, y: f64) -> Json {
    json!({
        "id": id,
        "kind": { "type": "button", "label": id },
        "frame": { "x": 0.0, "y": y, "w": 80.0, "h": 40.0 }
    })
}

fn text_entry(id: &str, variable: &str, y: f64) -> Json {
    json!({
        "id": id,
        "kind": { "type": "text_entry", "variable": variable },
        "frame": { "x": 0.0, "y": y, "w": 120.0, "h": 40.0 }
    })
}

fn marker(id: &str, y: f64) -> Json {
    json!({
        "id": id,
        "name": id,
        "kind": { "type": "marker", "title": id },
        "frame": { "x": 0.0, "y": y, "w": 32.0, "h": 32.0 }
    })
}

fn panel(id: &str, y: f64) -> Json {
    json!({
        "id": id,
        "kind": { "type": "scroll_panel", "content_height": 600.0 },
        "frame": { "x": 0.0, "y": y, "w": 200.0, "h": 100.0 }
    })
}

fn drag(id: &str, target: &str, y: f64) -> Json {
    json!({
        "id": id,
        "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
        "frame": { "x": 0.0, "y": y, "w": 40.0, "h": 40.0 },
        "drag": { "targets": [target] }
    })
}

fn drop_target(id: &str, y: f64) -> Json {
    json!({
        "id": id,
        "kind": { "type": "shape", "shape": "rectangle", "fill": "#334455" },
        "frame": { "x": 200.0, "y": y, "w": 80.0, "h": 80.0 }
    })
}

fn click_sets(object: &str, variable: &str) -> Json {
    json!({
        "when": { "event": "click", "object": object },
        "action": { "action": "set_variable", "variable": variable, "op": "add", "value": 1 }
    })
}

fn hover_sets(object: &str, variable: &str) -> Json {
    json!({
        "when": { "event": "hover_start", "object": object },
        "action": { "action": "set_variable", "variable": variable, "op": "add", "value": 1 }
    })
}

fn drop_sets(object: &str, target: &str, variable: &str) -> Json {
    json!({
        "when": { "event": "dropped_on", "object": object, "target": target },
        "action": { "action": "set_variable", "variable": variable, "op": "add", "value": 1 }
    })
}

fn dialog_layers_course() -> Course {
    base_course(json!([{
        "id": "s1",
        "title": "One",
        "duration_ms": 10000,
        "objects": [
            button("base_btn", 0.0),
            text_entry("base_input", "base_text", 50.0),
            marker("base_marker", 100.0),
            panel("base_panel", 150.0),
            drag("base_drag", "base_bin", 300.0),
            drop_target("base_bin", 300.0)
        ],
        "layers": [
            {
                "id": "std",
                "name": "Standard",
                "hide_other_layers": false,
                "objects": [
                    button("std_btn", 0.0),
                    text_entry("std_input", "std_text", 50.0),
                    marker("std_marker", 100.0),
                    panel("std_panel", 150.0),
                    drag("std_drag", "std_bin", 300.0),
                    drop_target("std_bin", 300.0)
                ],
                "triggers": [
                    click_sets("std_btn", "std_hits"),
                    hover_sets("std_btn", "std_hovers"),
                    drop_sets("std_drag", "std_bin", "std_dropped")
                ]
            },
            {
                "id": "dlg",
                "name": "Dialog",
                "presentation": "dialog",
                "hide_other_layers": false,
                "objects": [
                    button("dlg_btn", 0.0),
                    text_entry("dlg_input", "dlg_text", 50.0),
                    marker("dlg_marker", 100.0),
                    panel("dlg_panel", 150.0),
                    drag("dlg_drag", "dlg_bin", 300.0),
                    drop_target("dlg_bin", 300.0)
                ],
                "triggers": [
                    click_sets("dlg_btn", "dlg_hits"),
                    hover_sets("dlg_btn", "dlg_hovers"),
                    drop_sets("dlg_drag", "dlg_bin", "dlg_dropped")
                ]
            }
        ],
        "triggers": [
            click_sets("base_btn", "base_hits"),
            hover_sets("base_btn", "base_hovers"),
            drop_sets("base_drag", "base_bin", "base_dropped"),
            {
                "when": { "event": "timeline_starts" },
                "action": { "action": "show_layer", "layer": "std" }
            },
            {
                "when": { "event": "timeline_starts" },
                "action": { "action": "show_layer", "layer": "dlg" }
            }
        ]
    }]))
}

fn assert_blocked_clicks_and_hovers(p: &mut Player<'_>) {
    for object in ["base_btn", "std_btn"] {
        let fx = p.handle(&click(object));
        assert!(fx.is_empty(), "click {object}: {fx:?}");
        let fx = p.handle(&Input::HoverStart {
            object: object.to_owned(),
        });
        assert!(fx.is_empty(), "hover {object}: {fx:?}");
    }
    assert_eq!(number(p, "base_hits"), 0.0);
    assert_eq!(number(p, "base_hovers"), 0.0);
    assert_eq!(number(p, "std_hits"), 0.0);
    assert_eq!(number(p, "std_hovers"), 0.0);
}

fn assert_blocked_inputs_markers_panels_and_drops(p: &mut Player<'_>) {
    for object in ["base_input", "std_input"] {
        let fx = p.handle(&Input::SetInputValue {
            object: object.to_owned(),
            value: Value::Text("blocked".into()),
        });
        assert!(fx.is_empty(), "input {object}: {fx:?}");
    }
    assert_eq!(text(p, "base_text"), "");
    assert_eq!(text(p, "std_text"), "");
    for object in ["base_marker", "std_marker"] {
        let fx = p.handle(&Input::MarkerToggled {
            object: object.to_owned(),
        });
        assert!(fx.is_empty(), "marker {object}: {fx:?}");
    }
    assert_eq!(p.marker_open(), None);
    for object in ["base_panel", "std_panel"] {
        let fx = p.handle(&Input::PanelScrolled {
            object: object.to_owned(),
            offset: 120.0,
        });
        assert!(fx.is_empty(), "panel {object}: {fx:?}");
    }
    assert_eq!(p.panel_offset("base_panel"), 0.0);
    assert_eq!(p.panel_offset("std_panel"), 0.0);
    for object in ["base_drag", "std_drag"] {
        let fx = p.handle(&Input::ObjectDropped {
            object: object.to_owned(),
            x: 210.0,
            y: 310.0,
        });
        assert!(fx.is_empty(), "drop {object}: {fx:?}");
    }
    assert_eq!(number(p, "base_dropped"), 0.0);
    assert_eq!(number(p, "std_dropped"), 0.0);
}

fn assert_dialog_interactions_work(p: &mut Player<'_>) {
    p.handle(&click("dlg_btn"));
    p.handle(&Input::HoverStart {
        object: "dlg_btn".to_owned(),
    });
    p.handle(&Input::SetInputValue {
        object: "dlg_input".to_owned(),
        value: Value::Text("allowed".into()),
    });
    p.handle(&Input::PanelScrolled {
        object: "dlg_panel".to_owned(),
        offset: 120.0,
    });
    let fx = p.handle(&Input::ObjectDropped {
        object: "dlg_drag".to_owned(),
        x: 210.0,
        y: 310.0,
    });
    assert!(
        fx.iter()
            .any(|e| matches!(e, Effect::ObjectDropped { object, .. } if object == "dlg_drag")),
        "{fx:?}"
    );
    let fx = p.handle(&Input::MarkerToggled {
        object: "dlg_marker".to_owned(),
    });
    assert!(
        fx.iter()
            .any(|e| matches!(e, Effect::MarkerOpened { object } if object == "dlg_marker")),
        "{fx:?}"
    );
    assert_eq!(number(p, "dlg_hits"), 1.0);
    assert_eq!(number(p, "dlg_hovers"), 1.0);
    assert_eq!(text(p, "dlg_text"), "allowed");
    assert_eq!(p.panel_offset("dlg_panel"), 120.0);
    assert_eq!(number(p, "dlg_dropped"), 1.0);
    assert_eq!(p.marker_open(), Some("dlg_marker"));
}

fn assert_dialog_only_keyboard_order(p: &Player<'_>) {
    let kb = p.keyboard_objects();
    assert!(kb.contains(&"dlg_btn".to_owned()), "{kb:?}");
    for blocked in [
        "base_btn",
        "base_input",
        "base_marker",
        "base_panel",
        "base_drag",
        "std_btn",
        "std_input",
        "std_marker",
        "std_panel",
        "std_drag",
    ] {
        assert!(!kb.contains(&blocked.to_owned()), "{blocked}: {kb:?}");
    }
    for id in &kb {
        assert!(
            id.starts_with("dlg_"),
            "non-dialog object {id} in keyboard order: {kb:?}"
        );
    }
}

#[test]
fn m97_t1_dialog_blocks_base_and_other_visible_layers() {
    let c = dialog_layers_course();
    let mut p = started(&c);
    assert_eq!(p.active_dialog_layer_id(), Some("dlg"));
    assert!(p.dialog_layer_open());
    assert_eq!(p.state().visible_layers, vec!["std", "dlg"]);

    assert_blocked_clicks_and_hovers(&mut p);
    assert_blocked_inputs_markers_panels_and_drops(&mut p);
    assert_dialog_interactions_work(&mut p);
    assert_dialog_only_keyboard_order(&p);
}

fn chrome_dialog_course() -> Course {
    base_course(json!([
        {
            "id": "s1",
            "title": "One",
            "duration_ms": 10000,
            "objects": [button("open", 0.0)],
            "layers": [{
                "id": "dlg",
                "name": "Dialog",
                "presentation": "dialog",
                "hide_other_layers": false,
                "objects": []
            }],
            "triggers": [
                {
                    "when": { "event": "click", "object": "open" },
                    "action": { "action": "show_layer", "layer": "dlg" }
                },
                {
                    "when": { "event": "submit" },
                    "action": { "action": "set_variable", "variable": "submitted", "value": true }
                }
            ]
        },
        { "id": "s2", "title": "Two", "duration_ms": 10000 }
    ]))
}

fn assert_dialog_blocks_chrome(p: &mut Player<'_>) {
    assert!(!p.can_swipe_next());
    assert!(!p.can_swipe_previous());
    assert!(!p.seek_info().seek_allowed);
    assert!(!p.seek_allowed());
    for input in [
        Input::Next,
        Input::Previous,
        Input::SwipeNext,
        Input::SwipePrevious,
    ] {
        let fx = p.handle(&input);
        assert!(warned(&fx), "{input:?}: {fx:?}");
        assert_eq!(
            p.current_slide().map(|s| s.id.as_str()),
            Some("s1"),
            "{input:?} moved the slide"
        );
    }
    let fx = p.handle(&Input::GoTo {
        slide: "s2".to_owned(),
    });
    assert!(warned(&fx), "{fx:?}");
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s1"));
    let fx = p.handle(&Input::PlayerPause);
    assert!(fx.is_empty(), "{fx:?}");
    assert!(!p.seek_info().paused);
    let fx = p.handle(&Input::PlayerResume);
    assert!(fx.is_empty(), "{fx:?}");
    assert!(!p.seek_info().paused);
    let fx = p.handle(&Input::PlayerSeek { ms: 500 });
    assert!(warned(&fx), "{fx:?}");
    assert_eq!(p.slide_elapsed_ms(), 0);
    assert!(!p.seek_info().seek_allowed);
    let fx = p.handle(&Input::Submit);
    assert!(warned(&fx), "{fx:?}");
    assert!(!flag(p, "submitted"));
    let fx = p.handle(&Input::OpenResource {
        resource: "res".to_owned(),
    });
    assert!(warned(&fx), "{fx:?}");
    assert!(!fx.iter().any(|e| matches!(e, Effect::OpenUrl { .. })));
    p.handle(&Input::SetSpeed { rate: 1.5 });
    assert!((p.speed() - 1.0).abs() < f32::EPSILON);
    let fx = p.handle(&Input::ExitReview);
    assert!(warned(&fx), "{fx:?}");
}

fn assert_hidden_dialog_reenables_chrome(p: &mut Player<'_>) {
    assert!(p.can_swipe_next());
    assert!(p.can_swipe_previous());
    assert!(p.seek_info().seek_allowed);
    let fx = p.handle(&Input::PlayerPause);
    assert!(fx.is_empty(), "{fx:?}");
    assert!(p.seek_info().paused);
    p.handle(&Input::PlayerResume);
    assert!(!p.seek_info().paused);
    let fx = p.handle(&Input::PlayerSeek { ms: 500 });
    assert!(!warned(&fx), "{fx:?}");
    assert_eq!(p.slide_elapsed_ms(), 500);
    let fx = p.handle(&Input::Submit);
    assert!(!warned(&fx), "{fx:?}");
    assert!(flag(p, "submitted"));
    let fx = p.handle(&Input::OpenResource {
        resource: "res".to_owned(),
    });
    assert!(!warned(&fx), "{fx:?}");
    assert!(fx.iter().any(|e| matches!(
        e,
        Effect::OpenUrl { url } if url == "https://example.com/help"
    )));
    p.handle(&Input::SetSpeed { rate: 1.5 });
    assert!((p.speed() - 1.5).abs() < f32::EPSILON);
}

#[test]
fn m97_t1_dialog_disables_chrome_and_reenables_after_hide() {
    let c = chrome_dialog_course();
    let mut p = started(&c);
    assert!(p.can_swipe_next());
    assert!(p.can_swipe_previous());
    assert!(p.seek_info().seek_allowed);

    p.handle(&click("open"));
    assert!(p.dialog_layer_open());
    assert_dialog_blocks_chrome(&mut p);

    let fx = p.handle(&Input::Key {
        key: "escape".to_owned(),
    });
    assert!(
        fx.contains(&Effect::LayerHidden {
            layer: "dlg".to_owned()
        }),
        "{fx:?}"
    );
    assert!(!p.dialog_layer_open());
    assert_hidden_dialog_reenables_chrome(&mut p);

    // PlayerResume is ignored while a dialog is open even if paused beforehand.
    p.handle(&Input::PlayerPause);
    assert!(p.seek_info().paused);
    p.handle(&click("open"));
    assert!(p.dialog_layer_open());
    let fx = p.handle(&Input::PlayerResume);
    assert!(fx.is_empty(), "{fx:?}");
    assert!(p.seek_info().paused);
    p.handle(&Input::Key {
        key: "escape".to_owned(),
    });
    p.handle(&Input::PlayerResume);
    assert!(!p.seek_info().paused);

    // Navigation works again after hiding the dialog.
    p.handle(&Input::GoTo {
        slide: "s2".to_owned(),
    });
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s2"));
    p.handle(&Input::Previous);
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s1"));
    p.handle(&Input::Next);
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s2"));
    p.handle(&Input::SwipePrevious);
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s1"));
    p.handle(&Input::SwipeNext);
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s2"));
}

#[test]
fn m97_t1_dialog_pauses_and_resumes_base_timeline_respecting_trigger() {
    let c = base_course(json!([{
        "id": "s1",
        "title": "One",
        "duration_ms": 10000,
        "objects": [button("open", 0.0)],
        "layers": [{
            "id": "dlg",
            "name": "Dialog",
            "presentation": "dialog",
            "hide_other_layers": false,
            "objects": [button("pause_base", 100.0)],
            "triggers": [{
                "when": { "event": "click", "object": "pause_base" },
                "action": { "action": "pause_timeline", "timeline": "slide" }
            }]
        }],
        "triggers": [{
            "when": { "event": "click", "object": "open" },
            "action": { "action": "show_layer", "layer": "dlg" }
        }]
    }]));
    let mut p = started(&c);
    p.handle(&Input::Tick { ms: 1000 });
    assert_eq!(p.slide_elapsed_ms(), 1000);

    p.handle(&click("open"));
    assert!(p.dialog_layer_open());
    p.handle(&Input::Tick { ms: 1000 });
    assert_eq!(
        p.slide_elapsed_ms(),
        1000,
        "the dialog holds the base clock"
    );

    p.handle(&Input::Key {
        key: "escape".to_owned(),
    });
    assert!(!p.dialog_layer_open());
    p.handle(&Input::Tick { ms: 1000 });
    assert_eq!(p.slide_elapsed_ms(), 2000, "the base clock resumes");

    // A trigger pausing the base while the dialog is open keeps it paused
    // after the dialog hides.
    p.handle(&click("open"));
    p.handle(&click("pause_base"));
    assert!(p.state().base.paused);
    p.handle(&Input::Key {
        key: "escape".to_owned(),
    });
    assert!(!p.dialog_layer_open());
    assert!(p.state().base.paused);
    p.handle(&Input::Tick { ms: 1000 });
    assert_eq!(p.slide_elapsed_ms(), 2000);
}

#[test]
fn m97_t1_esc_hides_top_dialog_and_hands_modality_to_lower_dialog() {
    let c = base_course(json!([
        {
            "id": "s1",
            "title": "One",
            "duration_ms": 10000,
            "objects": [button("base_btn", 0.0)],
            "layers": [
                {
                    "id": "lower",
                    "name": "Lower dialog",
                    "presentation": "dialog",
                    "hide_other_layers": false,
                    "objects": [button("low_btn", 0.0)],
                    "triggers": [click_sets("low_btn", "lower_hits")]
                },
                {
                    "id": "top",
                    "name": "Top dialog",
                    "presentation": "dialog",
                    "hide_other_layers": false,
                    "objects": [button("top_btn", 0.0)],
                    "triggers": [click_sets("top_btn", "top_hits")]
                }
            ],
            "triggers": [
                click_sets("base_btn", "base_hits"),
                {
                    "when": { "event": "timeline_starts" },
                    "action": { "action": "show_layer", "layer": "lower" }
                },
                {
                    "when": { "event": "timeline_starts" },
                    "action": { "action": "show_layer", "layer": "top" }
                }
            ]
        },
        { "id": "s2", "title": "Two", "duration_ms": 10000 }
    ]));
    let mut p = started(&c);
    assert_eq!(p.state().visible_layers, vec!["lower", "top"]);
    assert_eq!(p.active_dialog_layer_id(), Some("top"));
    assert!(p.layer_input_blocked(None));
    assert!(p.layer_input_blocked(Some("lower")));
    assert!(!p.layer_input_blocked(Some("top")));

    p.handle(&click("top_btn"));
    assert_eq!(number(&p, "top_hits"), 1.0);
    p.handle(&click("low_btn"));
    p.handle(&click("base_btn"));
    assert_eq!(number(&p, "lower_hits"), 0.0);
    assert_eq!(number(&p, "base_hits"), 0.0);

    let fx = p.handle(&Input::Key {
        key: "escape".to_owned(),
    });
    assert!(
        fx.contains(&Effect::LayerHidden {
            layer: "top".to_owned()
        }),
        "{fx:?}"
    );
    assert_eq!(p.active_dialog_layer_id(), Some("lower"));

    p.handle(&click("low_btn"));
    p.handle(&click("base_btn"));
    assert_eq!(number(&p, "lower_hits"), 1.0);
    assert_eq!(number(&p, "base_hits"), 0.0);

    let fx = p.handle(&Input::Key {
        key: "escape".to_owned(),
    });
    assert!(
        fx.contains(&Effect::LayerHidden {
            layer: "lower".to_owned()
        }),
        "{fx:?}"
    );
    assert!(!p.dialog_layer_open());
    assert!(!p.layer_input_blocked(None));
    assert!(!p.layer_input_blocked(Some("lower")));

    p.handle(&click("base_btn"));
    assert_eq!(number(&p, "base_hits"), 1.0);
    assert!(p.can_swipe_next());
    p.handle(&Input::Next);
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s2"));
}

#[test]
fn m97_t1_esc_closes_dialog_inside_lightbox_before_lightbox() {
    let c = base_course(json!([
        {
            "id": "s1",
            "title": "One",
            "objects": [button("open_box", 0.0)],
            "triggers": [{
                "when": { "event": "click", "object": "open_box" },
                "action": { "action": "lightbox_slide", "slide": "box" }
            }]
        },
        {
            "id": "box",
            "title": "Box",
            "objects": [button("open_dialog", 0.0)],
            "layers": [{
                "id": "dlg",
                "name": "Dialog",
                "presentation": "dialog",
                "hide_other_layers": false,
                "objects": [button("dlg_btn", 0.0)]
            }],
            "triggers": [{
                "when": { "event": "click", "object": "open_dialog" },
                "action": { "action": "show_layer", "layer": "dlg" }
            }]
        }
    ]));
    let mut p = started(&c);
    p.handle(&click("open_box"));
    assert!(p.lightbox_open());
    assert_eq!(p.lightbox_slide_id(), Some("box"));

    p.handle(&click("open_dialog"));
    assert_eq!(p.active_dialog_layer_id(), Some("dlg"));

    let fx = p.handle(&Input::Key {
        key: "escape".to_owned(),
    });
    assert!(
        fx.iter()
            .any(|e| matches!(e, Effect::LayerHidden { layer } if layer == "dlg")),
        "{fx:?}"
    );
    assert!(!p.dialog_layer_open());
    assert!(
        p.lightbox_open(),
        "the first Escape leaves the lightbox open"
    );

    let fx = p.handle(&Input::Key {
        key: "escape".to_owned(),
    });
    assert!(
        fx.iter()
            .any(|e| matches!(e, Effect::LightboxClosed { .. })),
        "{fx:?}"
    );
    assert!(!p.lightbox_open());
}

#[test]
fn m97_t1_timers_variables_and_lightbox_still_work_with_dialog_open() {
    let c = base_course(json!([
        {
            "id": "s1",
            "title": "One",
            "duration_ms": 10000,
            "objects": [button("open_dialog", 0.0)],
            "layers": [{
                "id": "dlg",
                "name": "Dialog",
                "presentation": "dialog",
                "hide_other_layers": false,
                "duration_ms": 10000,
                "objects": [
                    {
                        "id": "dlg_timer",
                        "kind": { "type": "timer", "duration_ms": 1000, "autostart": true },
                        "frame": { "x": 0.0, "y": 50.0, "w": 120.0, "h": 40.0 }
                    },
                    button("dlg_btn", 100.0),
                    button("open_box", 150.0)
                ],
                "triggers": [
                    {
                        "when": { "event": "timer_ends", "timer": "dlg_timer" },
                        "action": { "action": "set_variable", "variable": "timer_fired", "value": true }
                    },
                    {
                        "when": { "event": "click", "object": "dlg_btn" },
                        "action": { "action": "set_variable", "variable": "flag", "value": true }
                    },
                    {
                        "when": { "event": "variable_changes", "variable": "flag" },
                        "action": { "action": "set_variable", "variable": "chain", "value": true }
                    },
                    {
                        "when": { "event": "click", "object": "open_box" },
                        "action": { "action": "lightbox_slide", "slide": "box" }
                    }
                ]
            }],
            "triggers": [{
                "when": { "event": "click", "object": "open_dialog" },
                "action": { "action": "show_layer", "layer": "dlg" }
            }]
        },
        { "id": "box", "title": "Box", "objects": [] }
    ]));
    let mut p = started(&c);
    p.handle(&click("open_dialog"));
    assert!(p.dialog_layer_open());

    p.handle(&Input::Tick { ms: 1000 });
    assert!(flag(&p, "timer_fired"), "the dialog layer timer ran");

    p.handle(&click("dlg_btn"));
    assert!(flag(&p, "flag"));
    assert!(flag(&p, "chain"), "the variable trigger fired");

    p.handle(&click("open_box"));
    assert!(p.lightbox_open());
    assert_eq!(p.lightbox_slide_id(), Some("box"));
}

#[test]
fn paused_player_runs_timed_dialog_and_stays_paused_after_auto_close() {
    let mut timed = button("timed", 100.0);
    timed["timing"] = json!({"start_ms": 500});
    let c = base_course(json!([{
        "id": "s1", "title": "One", "duration_ms": 10000,
        "objects": [button("open", 0.0)],
        "layers": [{
            "id": "dlg", "name": "Dialog", "presentation": "dialog",
            "duration_ms": 1000, "hide_when_timeline_ends": true,
            "objects": [timed]
        }],
        "triggers": [{
            "when": {"event": "click", "object": "open"},
            "action": {"action": "show_layer", "layer": "dlg"}
        }]
    }]));
    let mut p = started(&c);
    p.handle(&Input::Tick { ms: 250 });
    p.handle(&Input::PlayerPause);
    p.handle(&click("open"));
    assert!(p.dialog_layer_open());
    p.handle(&Input::PlayerResume);
    assert!(p.player_paused());
    assert_eq!(p.next_wake_ms(), Some(500));
    p.handle(&Input::Tick { ms: 499 });
    assert!(!p.object_is_live("timed"));
    p.handle(&Input::Tick { ms: 1 });
    assert!(p.object_is_live("timed"));
    p.handle(&Input::Tick { ms: 500 });
    assert!(!p.dialog_layer_open());
    assert!(p.player_paused());
    assert_eq!(p.next_wake_ms(), None);
    p.handle(&Input::Tick { ms: 1000 });
    assert_eq!(p.slide_elapsed_ms(), 250);
}

#[test]
fn dialog_drag_cannot_highlight_or_drop_on_base_target() {
    let mut bin = drop_target("bin", 100.0);
    bin["states"] = json!([{"name":"drag_over"}]);
    let c = base_course(json!([{
        "id": "s1", "title": "One", "objects": [bin],
        "layers": [{
            "id": "dlg", "name": "Dialog", "presentation": "dialog",
            "objects": [drag("item", "bin", 100.0)],
            "triggers": [drop_sets("item", "bin", "dlg_dropped")]
        }],
        "triggers": [{
            "when": {"event": "timeline_starts"},
            "action": {"action": "show_layer", "layer": "dlg"}
        }]
    }]));
    let mut p = started(&c);
    assert!(p.dialog_layer_open());
    p.handle(&Input::DragOver {
        item: "item".into(),
        target: Some("bin".into()),
    });
    assert_eq!(p.object_state("bin"), Some("normal"));
    let effects = p.handle(&Input::ObjectDropped {
        object: "item".into(),
        x: 220.0,
        y: 120.0,
    });
    assert!(
        !effects
            .iter()
            .any(|e| matches!(e, Effect::ObjectDropped { .. }))
    );
    assert_eq!(number(&p, "dlg_dropped"), 0.0);
}

#[test]
fn mlowa_l10_dialog_click_opener_tracks_click_and_double_click_and_ignores_timer_or_cross_slide_lightbox()
 {
    let c = base_course(json!([
        {
            "id": "s1",
            "title": "Main",
            "duration_ms": 10000,
            "objects": [
                button("open", 0.0),
                button("dbl", 60.0),
                button("unrelated", 120.0),
                button("open_lb", 180.0)
            ],
            "layers": [
                {
                    "id": "click_dlg",
                    "name": "Click dialog",
                    "presentation": "dialog",
                    "objects": [button("c_ok", 0.0)]
                },
                {
                    "id": "dbl_dlg",
                    "name": "Double-click dialog",
                    "presentation": "dialog",
                    "objects": [button("d_ok", 0.0)]
                },
                {
                    "id": "timed_dlg",
                    "name": "Timed dialog",
                    "presentation": "dialog",
                    "objects": [button("t_ok", 0.0)]
                }
            ],
            "triggers": [
                {
                    "when": { "event": "click", "object": "open" },
                    "action": { "action": "show_layer", "layer": "click_dlg" }
                },
                {
                    "when": { "event": "double_click", "object": "dbl" },
                    "action": { "action": "show_layer", "layer": "dbl_dlg" }
                },
                {
                    "when": { "event": "timeline_reaches", "ms": 1000 },
                    "action": { "action": "show_layer", "layer": "timed_dlg" }
                },
                {
                    "when": { "event": "click", "object": "open_lb" },
                    "action": { "action": "lightbox_slide", "slide": "lb" }
                }
            ]
        },
        {
            "id": "lb",
            "title": "Lightbox",
            "duration_ms": 10000,
            "objects": [button("lb_btn", 0.0)],
            "layers": [{
                "id": "lb_dlg",
                "name": "Lightbox dialog",
                "presentation": "dialog",
                "objects": [button("lb_ok", 0.0)]
            }],
            "triggers": [{
                "when": { "event": "timeline_starts" },
                "action": { "action": "show_layer", "layer": "lb_dlg" }
            }]
        }
    ]));
    let mut p = started(&c);

    // 1. Click-opened dialog records its clicking button.
    p.handle(&click("open"));
    assert_eq!(p.active_dialog_layer_id(), Some("click_dlg"));
    assert_eq!(p.dialog_click_opener(), Some("open"));
    p.handle(&Input::KeyPressed {
        key: "escape".into(),
    });
    assert_eq!(p.dialog_click_opener(), None);

    // 2. Double-click-opened dialog records its double-clicked button.
    p.handle(&Input::DoubleClick {
        object: "dbl".into(),
    });
    assert_eq!(p.active_dialog_layer_id(), Some("dbl_dlg"));
    assert_eq!(p.dialog_click_opener(), Some("dbl"));
    p.handle(&Input::KeyPressed {
        key: "escape".into(),
    });
    assert_eq!(p.dialog_click_opener(), None);

    // 3. Timed dialog after an unrelated click has no click opener.
    p.handle(&click("unrelated"));
    p.handle(&Input::Tick { ms: 1000 });
    assert_eq!(p.active_dialog_layer_id(), Some("timed_dlg"));
    assert_eq!(p.dialog_click_opener(), None);
    p.handle(&Input::KeyPressed {
        key: "escape".into(),
    });

    // 4. Base click opening a lightbox whose timeline_starts opens a dialog
    //    must not record the base-slide button as the lightbox dialog's opener.
    p.handle(&click("open_lb"));
    assert!(p.lightbox_open());
    assert_eq!(p.active_dialog_layer_id(), Some("lb_dlg"));
    assert_eq!(p.dialog_click_opener(), None);
}

#[test]
fn mlowa_l10_dialog_click_opener_survives_resume_and_skips_serialization() {
    let c = base_course(json!([{
        "id": "s1",
        "title": "Main",
        "duration_ms": 10000,
        "objects": [button("open", 0.0)],
        "layers": [{
            "id": "dlg",
            "name": "Dialog",
            "presentation": "dialog",
            "objects": [button("ok", 0.0)]
        }],
        "triggers": [{
            "when": { "event": "click", "object": "open" },
            "action": { "action": "show_layer", "layer": "dlg" }
        }]
    }]));
    let mut p = started(&c);
    let plan = p.play_plan();

    p.handle(&click("open"));
    assert_eq!(p.dialog_click_opener(), Some("open"));

    // Hosts like the editor Preview round-trip through PlayerState every frame.
    let state = p.into_state();
    let json_state = serde_json::to_value(&state).expect("serialize PlayerState");
    assert!(
        json_state.get("dialog_click").is_none(),
        "dialog_click is runtime-only and must not be serialized"
    );

    let mut resumed = Player::resume_trusted(&c, state, &plan).expect("resume_trusted");
    assert_eq!(
        resumed.dialog_click_opener(),
        Some("open"),
        "dialog_click_opener must survive into_state + resume_trusted"
    );

    resumed.handle(&Input::KeyPressed {
        key: "escape".into(),
    });
    assert_eq!(resumed.dialog_click_opener(), None);
    assert_eq!(resumed.state().dialog_click, None);
}

#[test]
fn mlowa_l11_opening_dialog_clears_blocked_markers_but_keeps_own_marker() {
    let c = base_course(json!([{
        "id": "s1",
        "title": "One",
        "duration_ms": 10000,
        "objects": [marker("base_pin", 0.0)],
        "layers": [
            {
                "id": "std",
                "name": "Standard",
                "hide_other_layers": false,
                "objects": [marker("std_pin", 60.0)]
            },
            {
                "id": "dlg1",
                "name": "First dialog",
                "presentation": "dialog",
                "hide_other_layers": false,
                "objects": [marker("dlg1_pin", 120.0)]
            },
            {
                "id": "dlg2",
                "name": "Second dialog",
                "presentation": "dialog",
                "hide_other_layers": false,
                "objects": [marker("dlg_pin", 180.0)]
            }
        ],
        "triggers": [
            {
                "when": { "event": "key_pressed", "key": "s" },
                "action": { "action": "show_layer", "layer": "std" }
            },
            {
                "when": { "event": "key_pressed", "key": "1" },
                "action": { "action": "show_layer", "layer": "dlg1" }
            },
            {
                "when": { "event": "key_pressed", "key": "2" },
                "action": { "action": "show_layer", "layer": "dlg2" }
            }
        ]
    }]));
    let mut p = started(&c);

    // 1. Opening a dialog silently clears an open base marker.
    p.handle(&Input::MarkerToggled {
        object: "base_pin".into(),
    });
    assert_eq!(p.marker_open(), Some("base_pin"));
    let effects = p.handle(&Input::KeyPressed { key: "1".into() });
    assert_eq!(p.active_dialog_layer_id(), Some("dlg1"));
    assert_eq!(p.marker_open(), None);
    assert!(
        !effects
            .iter()
            .any(|e| matches!(e, Effect::MarkerClosed { .. })),
        "blocked base marker must clear silently: {effects:?}"
    );
    p.handle(&Input::KeyPressed {
        key: "escape".into(),
    });
    assert!(!p.dialog_layer_open());

    // 2. Opening a dialog silently clears an open standard-layer marker.
    p.handle(&Input::KeyPressed { key: "s".into() });
    p.handle(&Input::MarkerToggled {
        object: "std_pin".into(),
    });
    assert_eq!(p.marker_open(), Some("std_pin"));
    let effects = p.handle(&Input::KeyPressed { key: "1".into() });
    assert_eq!(p.active_dialog_layer_id(), Some("dlg1"));
    assert_eq!(p.marker_open(), None);
    assert!(
        !effects
            .iter()
            .any(|e| matches!(e, Effect::MarkerClosed { .. })),
        "blocked standard-layer marker must clear silently: {effects:?}"
    );

    // 3. Opening a higher stacked dialog silently clears a lower dialog's marker.
    p.handle(&Input::MarkerToggled {
        object: "dlg1_pin".into(),
    });
    assert_eq!(p.marker_open(), Some("dlg1_pin"));
    let effects = p.handle(&Input::KeyPressed { key: "2".into() });
    assert_eq!(p.active_dialog_layer_id(), Some("dlg2"));
    assert_eq!(p.marker_open(), None);
    assert!(
        !effects
            .iter()
            .any(|e| matches!(e, Effect::MarkerClosed { .. })),
        "blocked lower-dialog marker must clear silently: {effects:?}"
    );

    // 4. A marker opened inside the active dialog stays open.
    p.handle(&Input::MarkerToggled {
        object: "dlg_pin".into(),
    });
    assert_eq!(p.marker_open(), Some("dlg_pin"));
    p.handle(&Input::Tick { ms: 100 });
    assert_eq!(p.marker_open(), Some("dlg_pin"));
}
