//! Break-it hunt (Area B, course): minimal failing tests for confirmed M110 bugs.

use coursecraft_course::{
    Color, Course, Layer, Object, ObjectKind, Rect, Scene, Slide, TextStyle, Theme, apply_theme,
    contrast_ratio, parse_color,
};

fn text_object(id: &str, text: &str, color: &str, frame: Rect) -> Object {
    let mut obj = Object {
        id: id.to_owned(),
        kind: ObjectKind::Text {
            text: text.to_owned(),
            style: TextStyle {
                color: Color(color.to_owned()),
                size: 24.0,
                ..TextStyle::default()
            },
            runs: Vec::new(),
            paragraphs: Vec::new(),
            autofit: coursecraft_course::Autofit::None,
            text_style: None,
            outline: None,
            fill: None,
            point_text: false,
        },
        frame,
        ..serde_json::from_value(serde_json::json!({
            "id": id,
            "kind": { "type": "text", "text": text },
            "frame": { "x": frame.x, "y": frame.y, "w": frame.w, "h": frame.h }
        }))
        .expect("object")
    };
    obj.locked = false;
    obj
}

#[test]
fn huntm110_b_contrast_fix_ignores_hidden_base_objects() {
    let theme = Theme {
        background: Color("#FFFFFF".to_owned()),
        text: Color("#111111".to_owned()),
        ..Theme::default()
    };
    let white_card: Object = serde_json::from_value(serde_json::json!({
        "id": "white_card",
        "frame": { "x": 0.0, "y": 0.0, "w": 400.0, "h": 300.0 },
        "kind": { "type": "shape", "shape": "rectangle", "fill": "#FFFFFF" }
    }))
    .expect("white card");
    let layer_txt = text_object(
        "layer_txt",
        "Overlay words",
        "#111111",
        Rect {
            x: 20.0,
            y: 20.0,
            w: 200.0,
            h: 60.0,
        },
    );
    let mut layer: Layer = serde_json::from_value(serde_json::json!({
        "id": "layer1",
        "name": "Overlay",
        "objects": []
    }))
    .expect("layer");
    layer.hidden_base_objects = vec!["white_card".to_owned()];
    layer.objects = vec![layer_txt];

    let mut slide: Slide = serde_json::from_value(serde_json::json!({
        "id": "slide1",
        "title": "One",
        "background": "#111111",
        "objects": []
    }))
    .expect("slide");
    slide.objects = vec![white_card];
    slide.layers = vec![layer];

    let mut course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "c1",
            "title": "Course",
            "scenes": []
        })
        .to_string(),
    )
    .expect("course");
    course.theme = theme.clone();
    course.scenes = vec![Scene {
        id: "scene1".to_owned(),
        title: "Scene 1".to_owned(),
        start_slide: None,
        slides: vec![slide],
    }];

    // Change theme text colour slightly while the layer hides `white_card`,
    // exposing the dark #111111 slide background underneath `layer_txt`.
    let new_theme = Theme {
        background: Color("#F8F8F8".to_owned()),
        text: Color("#151515".to_owned()),
        ..theme
    };
    let (after, report) = apply_theme(&course, &new_theme).expect("apply_theme");
    let color = match &after.scenes[0].slides[0].layers[0].objects[0].kind {
        ObjectKind::Text { style, .. } => style.color.0.clone(),
        _ => panic!("expected text"),
    };
    let ratio = contrast_ratio(
        parse_color(&Color(color.clone())).expect("fg"),
        parse_color(&Color("#111111".to_owned())).expect("bg"),
    );
    assert!(
        ratio >= 4.5,
        "layer text {color} on exposed #111111 slide background has contrast {ratio:.2}:1 (< 4.5:1); report={report:?}"
    );
}
