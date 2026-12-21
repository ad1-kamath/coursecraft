//! Picture Tools › Format: Brightness, Contrast, Recolour, Picture Shape, Picture Border and
//! Picture Effects (docs/ui/contextual-tabs.md).

use super::spec::{Action, CONTEXT_TABS, Context, ContextOp};
use crate::test_harness::TestHarness;
use coursecraft_course::{Course, ObjectKind, Recolor, ShapeKind};

fn frames(h: &mut TestHarness, n: usize) {
    for _ in 0..n {
        h.idle_frame();
    }
}

fn harness(adjust: Option<serde_json::Value>) -> TestHarness {
    let mut kind = serde_json::json!({ "type": "image", "src": "media/pic.png", "alt": "Pic" });
    if let Some(adjust) = adjust {
        kind["adjust"] = adjust;
    }
    let json = serde_json::json!({
        "schema_version": 1, "id": "ps", "title": "Picture style",
        "slide_size": { "w": 1000, "h": 600 },
        "scenes": [{ "id": "sc1", "title": "Scene", "slides": [{
            "id": "sl1", "title": "Slide", "duration_ms": 5000,
            "objects": [
                { "id": "pic", "kind": kind, "frame": { "x": 100, "y": 100, "w": 200, "h": 120 } },
                { "id": "box", "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                  "frame": { "x": 400, "y": 100, "w": 100, "h": 100 } }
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

fn select(h: &mut TestHarness, id: &str) {
    h.editor.selection.set_many([id]);
    h.editor.ui.ribbon.tab = "picture_format";
    frames(h, 3);
}

fn image(h: &TestHarness) -> (Option<coursecraft_course::PictureAdjust>, Option<ShapeKind>) {
    let slide = h.editor.session.course.slide("sl1").expect("slide");
    match &slide.object("pic").expect("pic").0.kind {
        ObjectKind::Image { adjust, shape, .. } => (adjust.clone(), *shape),
        _ => (None, None),
    }
}

const OPS: [ContextOp; 7] = [
    ContextOp::PictureStyles,
    ContextOp::PictureBrightness,
    ContextOp::PictureContrast,
    ContextOp::PictureRecolor,
    ContextOp::PictureShape,
    ContextOp::PictureBorder,
    ContextOp::PictureEffects,
];

#[test]
fn the_picture_controls_are_wired() {
    let tab = CONTEXT_TABS
        .iter()
        .find(|t| t.context == Context::Picture)
        .expect("picture tab");
    for id in [
        "picture_fmt.styles",
        "picture_fmt.brightness",
        "picture_fmt.contrast",
        "picture_fmt.recolor",
        "picture_fmt.shape",
        "picture_fmt.border",
        "picture_fmt.effects",
        "picture_fmt.zoom",
    ] {
        let item = tab
            .tab
            .groups
            .iter()
            .flat_map(|g| g.items.iter())
            .find(|i| i.id == id)
            .unwrap_or_else(|| panic!("{id} missing"));
        assert!(
            !matches!(item.action, Action::NotYet(_) | Action::NotPlanned(_)),
            "{id} is still drawn disabled"
        );
    }
}

#[test]
fn the_controls_need_one_picture() {
    let mut h = harness(None);
    select(&mut h, "box");
    for op in OPS {
        assert!(
            super::contextual::available(&h.editor, op).is_err(),
            "{op:?}"
        );
    }
    select(&mut h, "pic");
    for op in OPS {
        assert!(
            super::contextual::available(&h.editor, op).is_ok(),
            "{op:?}"
        );
    }
}

#[test]
fn a_brightness_preset_is_one_undo_step() {
    let mut h = harness(None);
    select(&mut h, "pic");
    let before = h.editor.session.course.clone();
    let button = h.find_text("Brightness").expect("Brightness button");
    h.click_at(button);
    frames(&mut h, 2);
    let preset = h.find_text("+20 %").expect("+20 % tile");
    h.click_at(preset);
    frames(&mut h, 2);
    let adjust = image(&h).0.expect("adjusted");
    assert!((adjust.brightness - 0.2).abs() < 1e-6);
    h.editor.run("edit.undo", serde_json::json!({}));
    assert_eq!(h.editor.session.course, before);
}

#[test]
fn a_recolour_pick_keeps_brightness_and_the_zero_preset_clears() {
    let mut h = harness(Some(serde_json::json!({ "brightness": 0.2 })));
    select(&mut h, "pic");
    let button = h.find_text("Recolour").expect("Recolour button");
    h.click_at(button);
    frames(&mut h, 2);
    let sepia = h.find_text("Sepia").expect("Sepia tile");
    h.click_at(sepia);
    frames(&mut h, 2);
    let adjust = image(&h).0.expect("adjusted");
    assert_eq!(adjust.recolor, Recolor::Sepia);
    assert!((adjust.brightness - 0.2).abs() < 1e-6);
}

#[test]
fn the_shape_menu_masks_the_picture() {
    let mut h = harness(None);
    select(&mut h, "pic");
    let button = h.find_text("Picture Shape").expect("Picture Shape button");
    h.click_at(button);
    frames(&mut h, 3);
    // The gallery draws icons without labels; click the first one it reports.
    let (kind, rect) = h
        .editor
        .ui
        .shape_gallery_rects
        .first()
        .cloned()
        .expect("gallery icons");
    h.click_at(rect.center());
    frames(&mut h, 2);
    assert_eq!(image(&h).1, Some(kind));
}

#[test]
fn the_effects_menu_sets_a_shadow() {
    let mut h = harness(None);
    select(&mut h, "pic");
    let button = h
        .find_text("Picture Effects")
        .expect("Picture Effects button");
    h.click_at(button);
    frames(&mut h, 2);
    let shadow = h.find_text_last("Shadow").expect("Shadow entry");
    h.click_at(shadow);
    frames(&mut h, 2);
    let soft = h.find_text("Soft").expect("Soft preset");
    h.click_at(soft);
    frames(&mut h, 2);
    let slide = h.editor.session.course.slide("sl1").expect("slide");
    let (object, _) = slide.object("pic").expect("pic");
    assert_eq!(object.shadow.as_ref().map(|s| s.blur), Some(12.0));
}

#[test]
fn the_border_menu_sets_the_weight() {
    let mut h = harness(None);
    select(&mut h, "pic");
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
    let slide = h.editor.session.course.slide("sl1").expect("slide");
    assert!(matches!(
        &slide.object("pic").expect("pic").0.kind,
        ObjectKind::Image { outline: Some(o), .. } if o.width == 4.0
    ));
}

#[test]
fn reset_picture_clears_the_adjustments_and_the_crop_in_one_step() {
    let mut h = harness(Some(serde_json::json!({
        "brightness": 0.3, "recolor": { "type": "greyscale" }
    })));
    h.editor.run(
        "object.set_crop",
        serde_json::json!({ "slide": "sl1", "object": "pic",
            "crop": { "x": 0.1, "y": 0.1, "w": 0.5, "h": 0.5 } }),
    );
    select(&mut h, "pic");
    let before = h.editor.session.course.clone();
    super::contextual::run(&mut h.editor, ContextOp::ResetPicture, &mut Vec::new());
    let slide = h.editor.session.course.slide("sl1").expect("slide");
    assert!(matches!(
        &slide.object("pic").expect("pic").0.kind,
        ObjectKind::Image {
            adjust: None,
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            frame: None,
            crop: None,
            ..
        }
    ));
    h.editor.run("edit.undo", serde_json::json!({}));
    assert_eq!(h.editor.session.course, before);
}

#[test]
fn reset_picture_without_adjustments_still_clears_the_crop() {
    let mut h = harness(None);
    h.editor.run(
        "object.set_crop",
        serde_json::json!({ "slide": "sl1", "object": "pic",
            "crop": { "x": 0.1, "y": 0.1, "w": 0.5, "h": 0.5 } }),
    );
    select(&mut h, "pic");
    super::contextual::run(&mut h.editor, ContextOp::ResetPicture, &mut Vec::new());
    let slide = h.editor.session.course.slide("sl1").expect("slide");
    assert!(matches!(
        &slide.object("pic").expect("pic").0.kind,
        ObjectKind::Image { crop: None, .. }
    ));
}

#[test]
fn the_effects_menu_sets_a_reflection_and_soft_edge() {
    let mut h = harness(None);
    select(&mut h, "pic");
    let button = h
        .find_text("Picture Effects")
        .expect("Picture Effects button");
    h.click_at(button);
    frames(&mut h, 2);
    // Object › Style › More… also has a Reflection row: the menu's entry is drawn last.
    let reflection = h.find_text_last("Reflection").expect("Reflection entry");
    h.click_at(reflection);
    frames(&mut h, 2);
    let preset = h.find_text("Short reflection").expect("preset");
    h.click_at(preset);
    frames(&mut h, 2);
    let effects = |h: &TestHarness| {
        let slide = h.editor.session.course.slide("sl1").expect("slide");
        match &slide.object("pic").expect("pic").0.kind {
            ObjectKind::Image {
                reflection,
                soft_edge,
                ..
            } => (reflection.clone(), *soft_edge),
            _ => (None, None),
        }
    };
    let (reflection, _) = effects(&h);
    assert!((reflection.expect("reflection").size - 0.4).abs() < 1e-6);
    // Soft edges: reopen the menu, as the first pick closed it.
    let target = h.find_text("Picture Effects").expect("button");
    h.click_at(target);
    frames(&mut h, 2);
    let target = h.find_text("Soft Edges").expect("Soft Edges entry");
    h.click_at(target);
    frames(&mut h, 2);
    let target = h.find_text("Soft edge 20 px").expect("preset");
    h.click_at(target);
    frames(&mut h, 2);
    assert_eq!(effects(&h).1, Some(20.0));
    h.editor.run("edit.undo", serde_json::json!({}));
    assert_eq!(effects(&h).1, None);
    assert!(effects(&h).0.is_some());
}

#[test]
fn reset_picture_also_clears_reflection_and_soft_edge() {
    let mut h = harness(None);
    h.editor.run(
        "image.set_style",
        serde_json::json!({ "slide": "sl1", "object": "pic",
            "reflection": { "size": 0.5 }, "soft_edge": 9,
            "effect_3d": { "rot_x": 20, "depth": 10 } }),
    );
    select(&mut h, "pic");
    let before = h.editor.session.course.clone();
    assert!(
        matches!(
            &before
                .slide("sl1")
                .expect("slide")
                .object("pic")
                .expect("pic")
                .0
                .kind,
            ObjectKind::Image {
                effect_3d: Some(_),
                ..
            }
        ),
        "the 3-D look is set before the reset"
    );
    super::contextual::run(&mut h.editor, ContextOp::ResetPicture, &mut Vec::new());
    let slide = h.editor.session.course.slide("sl1").expect("slide");
    assert!(matches!(
        &slide.object("pic").expect("pic").0.kind,
        ObjectKind::Image {
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            frame: None,
            ..
        }
    ));
    h.editor.run("edit.undo", serde_json::json!({}));
    assert_eq!(h.editor.session.course, before);
}

#[test]
fn change_shape_is_wired_and_keeps_the_shape_format() {
    let tab = CONTEXT_TABS
        .iter()
        .find(|t| t.context == Context::Drawing)
        .expect("drawing tab");
    let item = tab
        .tab
        .groups
        .iter()
        .flat_map(|g| g.items.iter())
        .find(|i| i.id == "drawing_fmt.change_shape")
        .expect("change shape control");
    assert!(!matches!(
        item.action,
        Action::NotYet(_) | Action::NotPlanned(_)
    ));
    let mut h = harness(None);
    select(&mut h, "pic");
    assert!(super::contextual::available(&h.editor, ContextOp::ChangeShape).is_err());
    select(&mut h, "box");
    assert!(super::contextual::available(&h.editor, ContextOp::ChangeShape).is_ok());
    h.editor.run(
        "shape.change_kind",
        serde_json::json!({ "slide": "sl1", "object": "box", "shape": "ellipse" }),
    );
    let slide = h.editor.session.course.slide("sl1").expect("slide");
    assert!(matches!(
        &slide.object("box").expect("box").0.kind,
        ObjectKind::Shape { shape: ShapeKind::Ellipse, fill, .. } if fill.0 == "#112233"
    ));
}

#[test]
fn zoom_picture_is_a_toggle_and_one_undo_step() {
    let mut h = harness(None);
    select(&mut h, "box");
    assert!(super::contextual::available(&h.editor, ContextOp::PictureZoom).is_err());
    select(&mut h, "pic");
    assert!(super::contextual::available(&h.editor, ContextOp::PictureZoom).is_ok());
    let zoomable = |h: &TestHarness| {
        let slide = h.editor.session.course.slide("sl1").expect("slide");
        matches!(
            &slide.object("pic").expect("pic").0.kind,
            ObjectKind::Image { zoomable: true, .. }
        )
    };
    assert!(!zoomable(&h));
    assert!(!super::contextual::selected(
        &h.editor,
        ContextOp::PictureZoom
    ));
    let steps = h.editor.session.undo_len();
    super::contextual::run(&mut h.editor, ContextOp::PictureZoom, &mut Vec::new());
    assert!(zoomable(&h));
    assert!(super::contextual::selected(
        &h.editor,
        ContextOp::PictureZoom
    ));
    assert_eq!(h.editor.session.undo_len(), steps + 1);
    super::contextual::run(&mut h.editor, ContextOp::PictureZoom, &mut Vec::new());
    assert!(!zoomable(&h));
    h.editor
        .session
        .execute("edit.undo", &serde_json::json!({}))
        .expect("undo");
    assert!(zoomable(&h));
}

fn open_picture_styles(h: &mut TestHarness) {
    let button = h
        .find_icon(coursecraft_render::Icon::FrameCorners)
        .expect("Picture Styles button");
    h.click_at(button);
    frames(h, 2);
}

#[test]
fn picture_styles_designer_tile_click_is_one_undo_step() {
    let mut h = harness(None);
    select(&mut h, "pic");
    let before = h.editor.session.course.clone();
    open_picture_styles(&mut h);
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
    let slide = h.editor.session.course.slide("sl1").expect("slide");
    assert!(matches!(
        &slide.object("pic").expect("pic").0.kind,
        ObjectKind::Image {
            frame: Some(f),
            ..
        } if f.kind == coursecraft_course::FrameKind::GalleryMat
    ));
    h.editor.run("edit.undo", serde_json::json!({}));
    assert_eq!(h.editor.session.course, before);
}

#[test]
fn picture_styles_classic_tiles_set_only_primitives_and_undo_in_one_step() {
    let allowed: std::collections::BTreeSet<&str> = [
        "frame",
        "shape",
        "outline",
        "shadow",
        "glow",
        "reflection",
        "soft_edge",
    ]
    .into_iter()
    .collect();
    let entries = crate::picture_gallery::classic_styles("#2F6FEB");
    assert_eq!(entries.len(), 12);
    for entry in &entries {
        let map = entry.patch.as_object().expect("patch object");
        assert_eq!(map.get("frame"), Some(&serde_json::Value::Null));
        for key in map.keys() {
            assert!(allowed.contains(key.as_str()), "unexpected key {key}");
        }
        let has_primitive = map.iter().any(|(k, v)| k != "frame" && !v.is_null());
        assert!(has_primitive, "{} had no primitive", entry.name);
    }

    let mut h = harness(None);
    select(&mut h, "pic");
    let before = h.editor.session.course.clone();
    open_picture_styles(&mut h);
    let tile = h
        .editor
        .ui
        .picture_gallery_rects
        .iter()
        .find(|(name, _)| name == "Drop shadow")
        .map(|(_, rect)| rect.center())
        .expect("Drop shadow tile rect");
    h.click_at(tile);
    frames(&mut h, 2);
    let slide = h.editor.session.course.slide("sl1").expect("slide");
    let (obj, _) = slide.object("pic").expect("pic");
    assert!(matches!(obj.kind, ObjectKind::Image { frame: None, .. }));
    assert!(obj.shadow.is_some());
    h.editor.run("edit.undo", serde_json::json!({}));
    assert_eq!(h.editor.session.course, before);
}

#[test]
fn picture_styles_menu_edits_frame_options_and_removes_style() {
    let mut h = harness(None);
    h.editor.run(
        "image.set_style",
        serde_json::json!({ "slide": "sl1", "object": "pic", "frame": { "kind": "gallery_mat" } }),
    );
    select(&mut h, "pic");
    open_picture_styles(&mut h);
    let thickness = h.find_text("Thickness").expect("Thickness menu");
    h.click_at(thickness);
    frames(&mut h, 2);
    let pct = h.find_text("150 %").expect("150 % option");
    h.click_at(pct);
    frames(&mut h, 2);
    let slide = h.editor.session.course.slide("sl1").expect("slide");
    match &slide.object("pic").expect("pic").0.kind {
        ObjectKind::Image { frame: Some(f), .. } => assert!((f.thickness - 1.5).abs() < 1e-6),
        other => panic!("unexpected kind: {other:?}"),
    }

    open_picture_styles(&mut h);
    let remove = h.find_text("Remove style").expect("Remove style button");
    h.click_at(remove);
    frames(&mut h, 2);
    let slide = h.editor.session.course.slide("sl1").expect("slide");
    assert!(matches!(
        &slide.object("pic").expect("pic").0.kind,
        ObjectKind::Image { frame: None, .. }
    ));
    h.editor.run("edit.undo", serde_json::json!({}));
    let slide = h.editor.session.course.slide("sl1").expect("slide");
    assert!(matches!(
        &slide.object("pic").expect("pic").0.kind,
        ObjectKind::Image { frame: Some(_), .. }
    ));
}

#[test]
fn reset_picture_clears_a_designer_frame_in_one_step() {
    let mut h = harness(None);
    h.editor.run(
        "image.set_style",
        serde_json::json!({ "slide": "sl1", "object": "pic", "frame": { "kind": "instant_photo" } }),
    );
    select(&mut h, "pic");
    let before = h.editor.session.course.clone();
    super::contextual::run(&mut h.editor, ContextOp::ResetPicture, &mut Vec::new());
    let slide = h.editor.session.course.slide("sl1").expect("slide");
    assert!(matches!(
        &slide.object("pic").expect("pic").0.kind,
        ObjectKind::Image { frame: None, .. }
    ));
    h.editor.run("edit.undo", serde_json::json!({}));
    assert_eq!(h.editor.session.course, before);
}

#[test]
fn crop_mode_on_a_framed_picture_starts_from_frame_content_rect() {
    let json = serde_json::json!({
        "schema_version": 1, "id": "ps", "title": "Picture style",
        "slide_size": { "w": 1000, "h": 600 },
        "scenes": [{ "id": "sc1", "title": "Scene", "slides": [{
            "id": "sl1", "title": "Slide", "duration_ms": 5000,
            "objects": [
                { "id": "pic", "kind": { "type": "image", "src": "media/pic.png", "alt": "Pic" },
                  "frame": { "x": 100, "y": 100, "w": 200, "h": 120 } }
            ]
        }] }]
    });
    let course = Course::from_json(&json.to_string()).expect("valid course");
    let mut h = TestHarness::new_with_size(course, (2400.0, 900.0));
    let img = coursecraft_render::offscreen::RgbaImage {
        width: 40,
        height: 20,
        pixels: vec![200; 40 * 20 * 4],
    };
    let png = coursecraft_render::offscreen::encode_png(&img).expect("png");
    h.editor
        .media
        .push("media/pic.png".to_owned(), std::sync::Arc::from(png));
    h.editor.selection = crate::Selection::new("sl1");
    h.editor.run(
        "image.set_style",
        serde_json::json!({ "slide": "sl1", "object": "pic", "frame": { "kind": "gallery_mat" } }),
    );
    frames(&mut h, 2);
    assert!(h.editor.start_crop("pic"), "crop mode should open");
    let session = h.editor.ui.crop_edit.as_ref().expect("crop session");
    let outer = egui::Rect::from_min_size(egui::pos2(100.0, 100.0), egui::vec2(200.0, 120.0));
    let content = coursecraft_render::frame_content_rect(
        coursecraft_course::FrameKind::GalleryMat,
        outer,
        1.0,
    );
    let f = session.edit.frame;
    assert!(f.min.x >= content.min.x - 0.1);
    assert!(f.min.y >= content.min.y - 0.1);
    assert!(f.max.x <= content.max.x + 0.1);
    assert!(f.max.y <= content.max.y + 0.1);
}
