//! M102 s1: Picture Styles and the other `image.set_style` ribbon controls work on one or
//! more selected pictures, in one undo step per pick.

use crate::ribbon::spec::ContextOp;
use crate::test_harness::TestHarness;
use coursecraft_course::{Course, ObjectKind, ShapeKind};

fn frames(h: &mut TestHarness, n: usize) {
    for _ in 0..n {
        h.idle_frame();
    }
}

fn harness() -> TestHarness {
    let json = serde_json::json!({
        "schema_version": 1, "id": "ps", "title": "Picture style",
        "slide_size": { "w": 1000, "h": 600 },
        "scenes": [{ "id": "sc1", "title": "Scene", "slides": [{
            "id": "sl1", "title": "Slide", "duration_ms": 5000,
            "objects": [
                { "id": "pic1", "kind": { "type": "image", "src": "media/pic1.png", "alt": "One" },
                  "frame": { "x": 60, "y": 100, "w": 200, "h": 120 } },
                { "id": "pic2", "kind": { "type": "image", "src": "media/pic2.png", "alt": "Two" },
                  "frame": { "x": 320, "y": 100, "w": 200, "h": 120 } },
                { "id": "box", "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                  "frame": { "x": 600, "y": 100, "w": 100, "h": 100 } }
            ]
        }] }]
    });
    let course = Course::from_json(&json.to_string()).expect("valid course");
    let mut h = TestHarness::new_with_size(course, (2400.0, 900.0));
    h.editor.ui.ribbon.visible = true;
    h.editor.selection = crate::Selection::new("sl1");
    frames(&mut h, 2);
    h
}

fn select_many(h: &mut TestHarness, ids: &[&str]) {
    h.editor.selection.set_many(ids.iter().copied());
    h.editor.ui.ribbon.tab = "picture_format";
    frames(h, 3);
}

fn kind_of<'a>(h: &'a TestHarness, id: &str) -> &'a ObjectKind {
    let slide = h.editor.session.course.slide("sl1").expect("slide");
    &slide.object(id).expect("object").0.kind
}

fn style_second(h: &mut TestHarness) {
    h.editor.run(
        "image.set_style",
        serde_json::json!({
            "slide": "sl1", "object": "pic2",
            "adjust": {"contrast": 0.3, "recolor": {"type": "sepia"}},
            "outline": {"color": "#993311", "width": 3, "dash": "dot"},
            "frame": {"kind": "instant_photo", "accent": "#335577"}
        }),
    );
    assert!(matches!(
        kind_of(h, "pic2"),
        ObjectKind::Image {
            adjust: Some(_),
            outline: Some(_),
            frame: Some(_),
            ..
        }
    ));
}

fn check_pick(h: &mut TestHarness, path: &[&str], change: impl Fn(&mut ObjectKind)) {
    select_many(h, &["pic1", "pic2"]);
    let before = h.editor.session.course.clone();
    let steps = h.editor.session.undo_len();
    for &label in path {
        let pos = if label == "Picture Styles" {
            h.find_icon(coursecraft_render::Icon::FrameCorners)
        } else {
            h.find_text(label)
        };
        h.click_at(pos.unwrap_or_else(|| panic!("missing {label}")));
        frames(h, 3);
    }
    assert_eq!(h.editor.session.undo_len(), steps + 1, "{path:?}");
    for id in ["pic1", "pic2"] {
        let mut expected = before
            .slide("sl1")
            .unwrap()
            .object(id)
            .unwrap()
            .0
            .kind
            .clone();
        change(&mut expected);
        assert_eq!(kind_of(h, id), &expected, "{path:?} on {id}");
    }
    h.editor.run("edit.undo", serde_json::json!({}));
    assert_eq!(h.editor.session.course, before);
}

#[test]
fn m102_s1_property_picks_preserve_each_pictures_other_settings() {
    let mut h = harness();
    style_second(&mut h);
    h.editor.run(
        "image.set_style",
        serde_json::json!({
            "slide": "sl1", "object": "pic1",
            "outline": {"color": "#112233", "width": 1},
            "frame": {"kind": "gallery_mat", "color": "#778899"}
        }),
    );
    check_pick(&mut h, &["Brightness", "+20 %"], |kind| {
        if let ObjectKind::Image { adjust, .. } = kind {
            adjust.get_or_insert_default().brightness = 0.2;
        }
    });
    check_pick(&mut h, &["Picture Border", "Weight", "4 px"], |kind| {
        if let ObjectKind::Image { outline, .. } = kind {
            outline.as_mut().unwrap().width = 4.0;
        }
    });
    check_pick(&mut h, &["Picture Styles", "Thickness", "150 %"], |kind| {
        if let ObjectKind::Image { frame, .. } = kind {
            frame.as_mut().unwrap().thickness = 1.5;
        }
    });
}

#[test]
fn m102_s1_remove_style_and_border_when_only_second_picture_is_styled() {
    let mut h = harness();
    style_second(&mut h);
    check_pick(&mut h, &["Picture Border", "No Border"], |kind| {
        if let ObjectKind::Image { outline, .. } = kind {
            *outline = None;
        }
    });
    check_pick(&mut h, &["Picture Styles", "Remove style"], |kind| {
        if let ObjectKind::Image { outline, frame, .. } = kind {
            *outline = None;
            *frame = None;
        }
    });
}

const STYLE_OPS: [ContextOp; 8] = [
    ContextOp::PictureStyles,
    ContextOp::PictureBrightness,
    ContextOp::PictureContrast,
    ContextOp::PictureRecolor,
    ContextOp::PictureShape,
    ContextOp::PictureBorder,
    ContextOp::PictureEffects,
    ContextOp::PictureZoom,
];

#[test]
fn m102_s1_picture_controls_enable_for_multiple_pictures_and_disable_for_mixed_selection() {
    let mut h = harness();

    select_many(&mut h, &["pic1", "pic2"]);
    for op in STYLE_OPS {
        assert!(
            crate::ribbon::contextual::available(&h.editor, op).is_ok(),
            "{op:?} should be available for two pictures"
        );
    }
    assert!(
        crate::ribbon::contextual::available(&h.editor, ContextOp::Crop).is_err(),
        "Crop stays single-picture only"
    );
    assert!(
        crate::ribbon::contextual::available(&h.editor, ContextOp::ResetPicture).is_err(),
        "Reset Picture stays single-picture only"
    );

    select_many(&mut h, &["pic1", "box"]);
    for op in STYLE_OPS {
        assert!(
            crate::ribbon::contextual::available(&h.editor, op).is_err(),
            "{op:?} should be disabled for a mixed selection"
        );
    }
}

#[test]
fn m102_s1_picture_styles_applies_to_multiple_pictures_in_one_undo_step() {
    let mut h = harness();
    select_many(&mut h, &["pic1", "pic2"]);
    let before = h.editor.session.course.clone();
    let steps = h.editor.session.undo_len();

    let button = h
        .find_icon(coursecraft_render::Icon::FrameCorners)
        .expect("Picture Styles button");
    h.click_at(button);
    frames(&mut h, 2);
    let tile = h
        .editor
        .ui
        .picture_gallery_rects
        .iter()
        .find(|(name, _)| name == "Gallery mat")
        .map(|(_, rect)| rect.center())
        .expect("Gallery mat tile rect");
    h.click_at(tile);
    frames(&mut h, 2);

    for id in ["pic1", "pic2"] {
        assert!(
            matches!(
                kind_of(&h, id),
                ObjectKind::Image {
                    frame: Some(f),
                    ..
                } if f.kind == coursecraft_course::FrameKind::GalleryMat
            ),
            "{id} should have received the Gallery mat frame"
        );
    }
    assert_eq!(
        h.editor.session.undo_len(),
        steps + 1,
        "both pictures change in exactly one undo step"
    );

    h.editor.run("edit.undo", serde_json::json!({}));
    assert_eq!(
        h.editor.session.course, before,
        "one undo reverts both pictures"
    );
}

#[test]
fn m102_s1_picture_border_shape_adjust_and_zoom_apply_to_multiple_pictures_in_one_undo() {
    let mut h = harness();
    select_many(&mut h, &["pic1", "pic2"]);

    // Brightness +20 %.
    let mut steps = h.editor.session.undo_len();
    let button = h.find_text("Brightness").expect("Brightness button");
    h.click_at(button);
    frames(&mut h, 2);
    let preset = h.find_text("+20 %").expect("+20 % tile");
    h.click_at(preset);
    frames(&mut h, 2);
    for id in ["pic1", "pic2"] {
        match kind_of(&h, id) {
            ObjectKind::Image {
                adjust: Some(a), ..
            } => {
                assert!((a.brightness - 0.2).abs() < 1e-6, "{id} brightness");
            }
            other => panic!("{id} has no adjustment: {other:?}"),
        }
    }
    assert_eq!(h.editor.session.undo_len(), steps + 1);

    // Picture Shape: a non-rectangle mask.
    steps = h.editor.session.undo_len();
    let button = h.find_text("Picture Shape").expect("Picture Shape button");
    h.click_at(button);
    frames(&mut h, 3);
    let (picked, rect) = h
        .editor
        .ui
        .shape_gallery_rects
        .iter()
        .find(|(kind, _)| *kind != ShapeKind::Rectangle)
        .cloned()
        .expect("a non-rectangle shape in the gallery");
    h.click_at(rect.center());
    frames(&mut h, 2);
    for id in ["pic1", "pic2"] {
        assert!(
            matches!(kind_of(&h, id), ObjectKind::Image { shape, .. } if *shape == Some(picked)),
            "{id} should be masked with {picked:?}"
        );
    }
    assert_eq!(h.editor.session.undo_len(), steps + 1);

    // Picture Border: weight 4 px.
    steps = h.editor.session.undo_len();
    let button = h
        .find_text("Picture Border")
        .expect("Picture Border button");
    h.click_at(button);
    frames(&mut h, 2);
    let weight = h.find_text("Weight").expect("Weight entry");
    h.click_at(weight);
    frames(&mut h, 2);
    let four = h.find_text("4 px").expect("4 px");
    h.click_at(four);
    frames(&mut h, 2);
    for id in ["pic1", "pic2"] {
        assert!(
            matches!(
                kind_of(&h, id),
                ObjectKind::Image { outline: Some(o), .. } if o.width == 4.0
            ),
            "{id} should have a 4 px border"
        );
    }
    assert_eq!(h.editor.session.undo_len(), steps + 1);

    // Zoom Picture: with only one picture zoomable the toggle reads off; running it
    // turns both on in one undo step and then reads on.
    h.editor.run(
        "image.set_style",
        serde_json::json!({ "slide": "sl1", "object": "pic1", "zoomable": true }),
    );
    assert!(
        !crate::ribbon::contextual::selected(&h.editor, ContextOp::PictureZoom),
        "not every picture is zoomable yet"
    );
    steps = h.editor.session.undo_len();
    crate::ribbon::contextual::run(&mut h.editor, ContextOp::PictureZoom, &mut Vec::new());
    for id in ["pic1", "pic2"] {
        assert!(
            matches!(kind_of(&h, id), ObjectKind::Image { zoomable: true, .. }),
            "{id} should be zoomable"
        );
    }
    assert!(
        crate::ribbon::contextual::selected(&h.editor, ContextOp::PictureZoom),
        "every selected picture is zoomable"
    );
    assert_eq!(h.editor.session.undo_len(), steps + 1);

    h.editor.run("edit.undo", serde_json::json!({}));
    assert!(
        matches!(
            kind_of(&h, "pic2"),
            ObjectKind::Image {
                zoomable: false,
                ..
            }
        ),
        "one undo turns pic2 back off"
    );
    assert!(
        matches!(
            kind_of(&h, "pic1"),
            ObjectKind::Image { zoomable: true, .. }
        ),
        "pic1 keeps the zoom it already had before that step"
    );
}
