//! M104 s2: paragraph reading direction in the course model.

use crate::{Paragraph, ParagraphDirection};

#[test]
fn m104_s2_default_paragraph_omits_direction() {
    let json = serde_json::to_string(&Paragraph::default()).unwrap_or_default();
    assert!(
        !json.contains("direction"),
        "default must omit direction: {json}"
    );
    assert_eq!(json, "{}");
}

#[test]
fn m104_s2_direction_json_round_trip() {
    for (dir, name) in [
        (ParagraphDirection::Ltr, "ltr"),
        (ParagraphDirection::Rtl, "rtl"),
    ] {
        let paragraph = Paragraph {
            direction: dir,
            ..Paragraph::default()
        };
        let json = serde_json::to_string(&paragraph).unwrap_or_default();
        assert_eq!(
            json,
            format!(r#"{{"direction":"{name}"}}"#),
            "serialised form for {name}"
        );
        let back: Paragraph = serde_json::from_str(&json).unwrap_or_default();
        assert_eq!(back.direction, dir);
        assert_eq!(back, paragraph);
    }
    // `auto` is the default and is omitted, so old files are unchanged.
    let auto = Paragraph {
        direction: ParagraphDirection::Auto,
        level: 2,
        ..Paragraph::default()
    };
    let json = serde_json::to_string(&auto).unwrap_or_default();
    assert!(!json.contains("direction"), "auto must be omitted: {json}");
    let back: Paragraph = serde_json::from_str(&json).unwrap_or_default();
    assert_eq!(back.direction, ParagraphDirection::Auto);
    assert_eq!(back, auto);
}

#[test]
fn m104_s2_old_paragraph_json_without_direction_loads_as_auto() {
    let loaded: Paragraph =
        serde_json::from_str(r#"{"list":"bullet","level":1,"line_spacing":1.5}"#)
            .unwrap_or_default();
    assert_eq!(loaded.direction, ParagraphDirection::Auto);
    // And it saves back byte-identical to the old form.
    let json = serde_json::to_string(&loaded).unwrap_or_default();
    assert_eq!(json, r#"{"list":"bullet","level":1,"line_spacing":1.5}"#);
}

#[test]
fn m104_s2_direction_ids_and_labels() {
    assert_eq!(
        ParagraphDirection::from_id("auto"),
        Some(ParagraphDirection::Auto)
    );
    assert_eq!(
        ParagraphDirection::from_id("ltr"),
        Some(ParagraphDirection::Ltr)
    );
    assert_eq!(
        ParagraphDirection::from_id("rtl"),
        Some(ParagraphDirection::Rtl)
    );
    assert_eq!(ParagraphDirection::from_id("sideways"), None);
    assert_eq!(ParagraphDirection::Auto.label(), "Auto");
    assert_eq!(ParagraphDirection::Ltr.label(), "Left to right");
    assert_eq!(ParagraphDirection::Rtl.label(), "Right to left");
    assert!(ParagraphDirection::Auto.is_auto());
    assert!(!ParagraphDirection::Rtl.is_auto());
}
