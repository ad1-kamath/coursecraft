use crate::Event;

#[test]
fn m94_t2_hover_start_restore_on_end_defaults_false_and_omitted_on_save() {
    let raw = r#"{"event":"hover_start","object":"btn-1"}"#;
    let parsed: Event =
        serde_json::from_str(raw).expect("parse hover_start without restore_on_end");
    assert_eq!(
        parsed,
        Event::HoverStart {
            object: "btn-1".into(),
            restore_on_end: false,
        }
    );

    let saved = serde_json::to_string(&parsed).expect("serialize hover_start");
    assert!(
        !saved.contains("restore_on_end"),
        "restore_on_end=false must be omitted on save, got: {saved}"
    );
}

#[test]
fn m94_t2_hover_start_restore_on_end_true_round_trips() {
    let ev = Event::HoverStart {
        object: "btn-1".into(),
        restore_on_end: true,
    };
    let saved = serde_json::to_string(&ev).expect("serialize hover_start");
    assert!(
        saved.contains("\"restore_on_end\":true"),
        "restore_on_end=true must serialize, got: {saved}"
    );
    let parsed: Event = serde_json::from_str(&saved).expect("round-trip parse");
    assert_eq!(parsed, ev);
}
