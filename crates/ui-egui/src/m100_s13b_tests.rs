//! M100 s13b: Right-click menus — Save as Picture, Replace with Picture, Insert Picture,
//! Edit Text, Change Shape, Default Shape & keyboard access (`Shift+F10`).

use crate::test_harness::TestHarness;
use crate::{ActiveArea, EditorRequest, PendingImagePick, PlacementTool};
use coursecraft_course::{Autofit, Course, ObjectKind, ShapeKind, StateExtraKind};
use egui::{Key, Modifiers, Order, Rect, pos2};
use serde_json::json;

fn png_bytes(w: u32, h: u32) -> Vec<u8> {
    let mut pixels = Vec::with_capacity((w * h * 4) as usize);
    for _ in 0..(w * h) {
        pixels.extend_from_slice(&[40, 120, 220, 255]);
    }
    let img = coursecraft_render::RgbaImage {
        width: w,
        height: h,
        pixels,
    };
    coursecraft_render::encode_png(&img).expect("encode test png")
}

fn select_one(editor: &mut crate::Editor, id: &str) {
    editor.selection.object = Some(id.to_owned());
    editor.selection.also.clear();
}

fn menu_test_course() -> Course {
    Course::from_json(
        &json!({
            "schema_version": 1,
            "id": "s13b-test",
            "title": "S13b Test",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene 1",
                "slides": [{
                    "id": "s1",
                    "title": "Intro Slide",
                    "background": "#FFFFFF",
                    "objects": [
                        {
                            "id": "shp-1",
                            "name": "Hero Box",
                            "kind": {
                                "type": "shape",
                                "shape": "rectangle",
                                "fill": "#224466",
                                "fill_style": {
                                    "type": "linear",
                                    "angle": 45.0,
                                    "stops": [
                                        { "position": 0.0, "color": "#224466" },
                                        { "position": 1.0, "color": "#5588BB" }
                                    ]
                                },
                                "outline": { "color": "#112233", "width": 3.0 },
                                "reflection": { "size": 0.4, "opacity": 0.5, "gap": 4.0 },
                                "soft_edge": 6.0,
                                "effect_3d": { "rot_x": 12.0, "rot_y": -10.0, "perspective": 25.0 },
                                "text": {
                                    "text": "Hello",
                                    "style": { "color": "#FFEEAA", "size": 24, "bold": true },
                                    "autofit": "shrink"
                                }
                            },
                            "opacity": 0.75,
                            "shadow": { "color": "#000000", "offset_x": 4.0, "offset_y": 4.0, "blur": 8.0 },
                            "glow": { "color": "#FFCC00", "size": 8.0 },
                            "frame": { "x": 100, "y": 100, "w": 200, "h": 120 },
                            "states": [
                                {
                                    "name": "hover",
                                    "fill": "#336699",
                                    "text": "Hovered"
                                },
                                {
                                    "name": "selected",
                                    "fill": "#4477AA"
                                }
                            ]
                        },
                        {
                            "id": "txt-1",
                            "name": "Note Text",
                            "kind": {
                                "type": "text",
                                "text": "Some notes",
                                "style": { "color": "#111111", "size": 20 }
                            },
                            "frame": { "x": 400, "y": 120, "w": 240, "h": 80 }
                        },
                        {
                            "id": "btn-1",
                            "name": "Next Button",
                            "kind": {
                                "type": "button",
                                "label": "Continue",
                                "fill": "#0066CC"
                            },
                            "frame": { "x": 400, "y": 260, "w": 180, "h": 52 }
                        },
                        {
                            "id": "grp-a",
                            "name": "Group A",
                            "group": "g1",
                            "kind": { "type": "shape", "shape": "ellipse", "fill": "#CC3344" },
                            "frame": { "x": 700, "y": 120, "w": 100, "h": 100 }
                        },
                        {
                            "id": "grp-b",
                            "name": "Group B",
                            "group": "g1",
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#33AA55" },
                            "frame": { "x": 760, "y": 160, "w": 100, "h": 100 }
                        },
                        {
                            "id": "img-1",
                            "name": "Photo",
                            "kind": { "type": "image", "src": "media/photo.png", "alt": "Photo" },
                            "frame": { "x": 100, "y": 360, "w": 160, "h": 120 },
                            "states": [{ "name": "selected" }]
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course")
}

fn open_canvas_menu_with_shift_f10(h: &mut TestHarness) {
    h.editor.ui.last_active_area = ActiveArea::Canvas;
    press_key(h, Key::F10, Modifiers::SHIFT);
    h.idle_frame();
}

fn foreground_popup_rect_and_texts(h: &mut TestHarness) -> (Option<Rect>, Vec<String>) {
    let mut texts = Vec::new();
    let mut rect: Option<Rect> = None;
    let raw_input = egui::RawInput {
        screen_rect: Some(h.screen_rect),
        ..Default::default()
    };
    let out = h.ctx.run_ui(raw_input, |ui| {
        let _ = h.editor.show(ui);
        let layers = crate::test_harness::capture_layers(ui.ctx());
        for (layer, shapes) in layers.iter().rev() {
            if layer.order != Order::Foreground {
                continue;
            }
            if let Some(area_rect) = ui.ctx().memory(|m| m.area_rect(layer.id))
                && area_rect.is_positive()
            {
                rect = Some(match rect {
                    Some(prev) => prev.union(area_rect),
                    None => area_rect,
                });
            }
            for c in shapes {
                if let egui::Shape::Text(t) = &c.shape {
                    texts.push(t.galley.text().to_owned());
                }
            }
        }
    });
    out.drop_without_applying_deltas();
    (rect, texts)
}

fn collect_menu_labels(
    ctx: &egui::Context,
    editor: &mut crate::Editor,
    draw: impl FnMut(&mut crate::Editor, &mut egui::Ui),
) -> Vec<String> {
    let mut draw = draw;
    let mut labels = Vec::new();
    let out = ctx.run_ui(egui::RawInput::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            draw(editor, ui);
        });
    });
    for shape in &out.shapes {
        if let egui::Shape::Text(t) = &shape.shape {
            labels.push(t.galley.text().to_owned());
        }
    }
    out.drop_without_applying_deltas();
    labels
}

#[test]
fn m100_s13b_save_as_picture_object_group_and_slide_no_course_change() {
    let mut h = TestHarness::new(menu_test_course());
    let rev0 = h.editor.session.revision;
    let undo0 = h.editor.session.undo_len();

    // 1. Single shape at 2x (default).
    select_one(&mut h.editor, "shp-1");
    crate::menu::save_objects_as_picture(&mut h.editor, 2.0);
    let reqs = h.frame(vec![]);
    let (png_obj, name_obj) = reqs
        .into_iter()
        .find_map(|r| match r {
            EditorRequest::SaveImage {
                png,
                suggested_name,
            } => Some((png, suggested_name)),
            _ => None,
        })
        .expect("SaveImage for object");
    assert_eq!(name_obj, "Hero Box.png");
    let decoded_obj = coursecraft_render::decode_png(&png_obj).expect("valid object png");
    assert!(decoded_obj.width >= 400);
    // Transparent corner on object export.
    assert_eq!(decoded_obj.pixels[3], 0);
    assert_eq!(h.editor.session.revision, rev0);
    assert_eq!(h.editor.session.undo_len(), undo0);

    // 2. Group selection.
    h.editor.select_object_group("grp-a");
    crate::menu::save_objects_as_picture(&mut h.editor, 1.0);
    let reqs = h.frame(vec![]);
    let png_grp = reqs
        .into_iter()
        .find_map(|r| match r {
            EditorRequest::SaveImage { png, .. } => Some(png),
            _ => None,
        })
        .expect("SaveImage for group");
    let decoded_grp = coursecraft_render::decode_png(&png_grp).expect("valid group png");
    assert!(decoded_grp.width >= 160 && decoded_grp.height >= 140);
    assert_eq!(h.editor.session.revision, rev0);
    assert_eq!(h.editor.session.undo_len(), undo0);

    // 3. Whole slide from empty canvas helper.
    crate::menu::save_slide_as_picture(&mut h.editor, "s1", 1.0);
    let reqs = h.frame(vec![]);
    let (png_slide, name_slide) = reqs
        .into_iter()
        .find_map(|r| match r {
            EditorRequest::SaveImage {
                png,
                suggested_name,
            } => Some((png, suggested_name)),
            _ => None,
        })
        .expect("SaveImage for slide");
    assert_eq!(name_slide, "Intro Slide.png");
    let decoded_slide = coursecraft_render::decode_png(&png_slide).expect("valid slide png");
    assert_eq!((decoded_slide.width, decoded_slide.height), (1280, 720));
    // Opaque slide background corner.
    assert_eq!(decoded_slide.pixels[3], 255);
    assert_eq!(h.editor.session.revision, rev0);
    assert_eq!(h.editor.session.undo_len(), undo0);

    // 4. Slide list menu action (`SaveAsPicture`).
    crate::slides::apply_slide_menu_action(
        &mut h.editor,
        crate::slides::SlideMenuAction::SaveAsPicture {
            slide: "s1".to_owned(),
            scale_x10: 20,
        },
    );
    let reqs = h.frame(vec![]);
    let png_list = reqs
        .into_iter()
        .find_map(|r| match r {
            EditorRequest::SaveImage { png, .. } => Some(png),
            _ => None,
        })
        .expect("SaveImage from slide list");
    let decoded_list = coursecraft_render::decode_png(&png_list).expect("valid slide list png");
    assert_eq!((decoded_list.width, decoded_list.height), (2560, 1440));
    assert_eq!(h.editor.session.revision, rev0);
    assert_eq!(h.editor.session.undo_len(), undo0);
}

#[test]
fn m100_s13b_replace_with_picture_and_insert_picture_at_click() {
    let mut h = TestHarness::new(menu_test_course());
    h.idle_frame();
    let sample_png = png_bytes(100, 50);

    // 0a. Locked shape -> Replace with Picture… is shown disabled with "Unlock the object first".
    h.editor
        .run(
            "object.lock",
            json!({ "slide": "s1", "object": "shp-1", "locked": true }),
        )
        .expect("lock shp-1");
    select_one(&mut h.editor, "shp-1");
    open_canvas_menu_with_shift_f10(&mut h);
    let replace_locked_pos = h
        .find_text_last("Replace with Picture…")
        .expect("Replace with Picture… must appear on locked shape");
    let locked_tip = h.probe_tooltip(replace_locked_pos);
    assert!(
        locked_tip
            .as_deref()
            .is_some_and(|t| t.contains("Unlock the object first")),
        "locked shape Replace with Picture… tooltip should mention unlock, got {locked_tip:?}"
    );
    h.click_at(replace_locked_pos);
    h.idle_frame();
    assert!(
        h.editor.pending_image_pick.is_none(),
        "clicking disabled Replace with Picture… on locked shape must not pick image"
    );
    press_key(&mut h, Key::Escape, Modifiers::NONE);
    h.editor
        .run(
            "object.lock",
            json!({ "slide": "s1", "object": "shp-1", "locked": false }),
        )
        .expect("unlock shp-1");

    // 0b. Multi-selection of replaceable shapes -> Replace with Picture… is shown disabled
    // with "Select a single object".
    h.editor.selection.set_many(["grp-a", "grp-b"]);
    open_canvas_menu_with_shift_f10(&mut h);
    let replace_multi_pos = h
        .find_text_last("Replace with Picture…")
        .expect("Replace with Picture… must appear disabled on multi-selection of shapes");
    let multi_tip = h.probe_tooltip(replace_multi_pos);
    assert!(
        multi_tip
            .as_deref()
            .is_some_and(|t| t.contains("Select a single object")),
        "multi-selection Replace with Picture… tooltip should say Select a single object, got {multi_tip:?}"
    );
    h.click_at(replace_multi_pos);
    h.idle_frame();
    assert!(
        h.editor.pending_image_pick.is_none(),
        "clicking disabled Replace with Picture… on multi-selection must not pick image"
    );
    press_key(&mut h, Key::Escape, Modifiers::NONE);

    // 1. Text box with text -> Replace with Picture…
    select_one(&mut h.editor, "txt-1");
    let labels = collect_menu_labels(&h.ctx, &mut h.editor, crate::menu::show_object_row_menu);
    assert!(
        labels.iter().any(|l| l.contains("Replace with Picture…")),
        "missing Replace with Picture… on text box: {labels:?}"
    );
    h.editor.pending_image_pick = Some(PendingImagePick::ReplaceWithPicture("txt-1".to_owned()));
    let undo_before = h.editor.session.undo_len();
    h.editor
        .import_image("diagram.png", &sample_png)
        .expect("import_image succeeds");
    assert_eq!(h.editor.session.undo_len(), undo_before + 1);
    let (txt_replaced, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object("txt-1")
        .unwrap();
    assert!(matches!(txt_replaced.kind, ObjectKind::Image { .. }));
    assert!(
        h.editor.ui.status_message.is_some(),
        "status bar must note lost text"
    );

    // 2. Shape with text and state -> Replace with Picture…
    h.editor.ui.status_message = None;
    select_one(&mut h.editor, "shp-1");
    h.editor.pending_image_pick = Some(PendingImagePick::ReplaceWithPicture("shp-1".to_owned()));
    let undo_before = h.editor.session.undo_len();
    h.editor
        .import_image("hero.png", &sample_png)
        .expect("import_image succeeds");
    assert_eq!(h.editor.session.undo_len(), undo_before + 1);
    let (shp_replaced, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object("shp-1")
        .unwrap();
    assert!(matches!(shp_replaced.kind, ObjectKind::Image { .. }));
    assert!(
        h.editor.ui.status_message.is_some(),
        "status bar must note lost text/state formatting"
    );

    // 3. Insert Picture… at right-clicked point on empty canvas.
    let click_pt = pos2(900.0, 500.0);
    h.editor.selection.clear_objects();
    h.editor.ui.canvas_context_pos = Some(click_pt);
    let bg_labels = collect_menu_labels(
        &h.ctx,
        &mut h.editor,
        crate::menu::show_canvas_background_menu,
    );
    assert!(
        bg_labels.iter().any(|l| l.contains("Insert Picture…")),
        "missing Insert Picture… on background menu: {bg_labels:?}"
    );
    h.editor.pending_image_pick = Some(PendingImagePick::InsertAt(click_pt));
    h.editor
        .import_image("placed.png", &sample_png)
        .expect("import_image InsertAt succeeds");
    let inserted_id = h.editor.selection.object.clone().expect("selected image");
    let (inserted, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object(&inserted_id)
        .unwrap();
    assert!(matches!(inserted.kind, ObjectKind::Image { .. }));
    let cx = inserted.frame.x + inserted.frame.w * 0.5;
    let cy = inserted.frame.y + inserted.frame.h * 0.5;
    assert!(
        (cx - click_pt.x).abs() <= 2.0,
        "expected cx ~ 900, got {cx}"
    );
    assert!(
        (cy - click_pt.y).abs() <= 2.0,
        "expected cy ~ 500, got {cy}"
    );
}

#[test]
fn m100_s13b_edit_text_and_change_shape_from_context_menu() {
    let mut h = TestHarness::new(menu_test_course());
    h.idle_frame();

    // 1. Clicking Edit Text in the context menu starts inline edit on shape, text box, and button.
    for id in ["shp-1", "txt-1", "btn-1"] {
        select_one(&mut h.editor, id);
        open_canvas_menu_with_shift_f10(&mut h);
        let edit_pos = h
            .find_text_last("Edit Text")
            .unwrap_or_else(|| panic!("{id} menu missing Edit Text"));
        h.click_at(edit_pos);
        h.idle_frame();
        assert_eq!(
            h.editor.ui.inline_edit.as_ref().map(|e| e.object.as_str()),
            Some(id),
            "clicking Edit Text in menu must start inline edit on {id}"
        );
        h.editor.ui.inline_edit = None;
        h.idle_frame();
    }

    // 2. When locked, Edit Text and Change Shape are disabled with reason and do not trigger.
    h.editor
        .run(
            "object.lock",
            json!({ "slide": "s1", "object": "shp-1", "locked": true }),
        )
        .expect("lock shp-1");
    select_one(&mut h.editor, "shp-1");
    open_canvas_menu_with_shift_f10(&mut h);
    let edit_locked_pos = h
        .find_text_last("Edit Text")
        .expect("Edit Text must appear on locked shape");
    let edit_tip = h.probe_tooltip(edit_locked_pos);
    assert!(
        edit_tip
            .as_deref()
            .is_some_and(|t| t.contains("Unlock the object first")),
        "locked Edit Text tooltip must mention unlock, got {edit_tip:?}"
    );
    let change_locked_pos = h
        .find_text_last("Change Shape")
        .expect("Change Shape must appear on locked shape");
    let change_tip = h.probe_tooltip(change_locked_pos);
    assert!(
        change_tip
            .as_deref()
            .is_some_and(|t| t.contains("Unlock the object first")),
        "locked Change Shape tooltip must mention unlock, got {change_tip:?}"
    );
    h.click_at(edit_locked_pos);
    h.idle_frame();
    assert!(
        h.editor.ui.inline_edit.is_none(),
        "clicking disabled Edit Text on locked shape must not start inline edit"
    );
    press_key(&mut h, Key::Escape, Modifiers::NONE);
    h.editor
        .run(
            "object.lock",
            json!({ "slide": "s1", "object": "shp-1", "locked": false }),
        )
        .expect("unlock shp-1");

    // 3. Change Shape ▸ via `contextual::change_shape_menu` on a single shape (one undo step).
    select_one(&mut h.editor, "shp-1");
    open_canvas_menu_with_shift_f10(&mut h);
    let change_pos = h
        .find_text_last("Change Shape")
        .expect("shape menu missing Change Shape");
    h.hover_at(change_pos);
    h.idle_frame();
    h.idle_frame();
    let ellipse_rect = h
        .editor
        .ui
        .shape_gallery_rects
        .iter()
        .find_map(|(k, r)| (*k == ShapeKind::Ellipse).then_some(*r))
        .expect("Ellipse tile in Change Shape submenu");
    let undo0 = h.editor.session.undo_len();
    h.click_at(ellipse_rect.center());
    h.idle_frame();
    assert_eq!(h.editor.session.undo_len(), undo0 + 1);
    let (shp, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object("shp-1")
        .unwrap();
    assert!(matches!(
        shp.kind,
        ObjectKind::Shape {
            shape: ShapeKind::Ellipse,
            ..
        }
    ));

    // 4. Change Shape ▸ via `contextual::change_shape_menu` on multi-selection (grp-a + grp-b)
    // changes all selected shapes in one undo step.
    h.editor.selection.set_many(["grp-a", "grp-b"]);
    open_canvas_menu_with_shift_f10(&mut h);
    let change_multi_pos = h
        .find_text_last("Change Shape")
        .expect("multi-shape menu missing Change Shape");
    h.hover_at(change_multi_pos);
    h.idle_frame();
    h.idle_frame();
    let rounded_rect = h
        .editor
        .ui
        .shape_gallery_rects
        .iter()
        .find_map(|(k, r)| (*k == ShapeKind::RoundedRectangle).then_some(*r))
        .expect("RoundedRectangle tile in multi-shape Change Shape submenu");
    let undo_multi = h.editor.session.undo_len();
    h.click_at(rounded_rect.center());
    h.idle_frame();
    assert_eq!(h.editor.session.undo_len(), undo_multi + 1);
    for id in ["grp-a", "grp-b"] {
        let (obj, _) = h
            .editor
            .session
            .course
            .slide("s1")
            .unwrap()
            .object(id)
            .unwrap();
        assert!(
            matches!(
                obj.kind,
                ObjectKind::Shape {
                    shape: ShapeKind::RoundedRectangle,
                    ..
                }
            ),
            "{id} should have changed to RoundedRectangle"
        );
    }
}

fn open_default_shape_submenu(h: &mut TestHarness) -> Vec<String> {
    open_canvas_menu_with_shift_f10(h);
    let default_menu_pos = h
        .find_text_last("Default shape")
        .expect("Default shape submenu");
    h.hover_at(default_menu_pos);
    h.idle_frame();
    h.idle_frame();
    foreground_popup_rect_and_texts(h).1
}

fn assert_shape_inherits_default_style(obj: &coursecraft_course::Object) {
    match &obj.kind {
        ObjectKind::Shape {
            fill,
            fill_style,
            outline,
            reflection,
            soft_edge,
            effect_3d,
            ..
        } => {
            assert_eq!(fill.0, "#224466");
            assert!(fill_style.is_some(), "fill_style must be inherited");
            assert_eq!(
                outline.as_ref().map(|o| o.color.0.as_str()),
                Some("#112233")
            );
            assert!(reflection.is_some(), "reflection must be inherited");
            assert_eq!(*soft_edge, Some(6.0), "soft_edge must be inherited");
            assert!(effect_3d.is_some(), "effect_3d must be inherited");
        }
        other => panic!("expected shape, got {other:?}"),
    }
    assert!((obj.opacity - 0.75).abs() < 1e-4);
    assert!(obj.shadow.is_some());
    assert!(obj.glow.is_some());
}

fn assert_shape_uses_standard_default(obj: &coursecraft_course::Object) {
    match &obj.kind {
        ObjectKind::Shape {
            fill,
            fill_style,
            outline,
            reflection,
            soft_edge,
            effect_3d,
            ..
        } => {
            assert_eq!(fill.0, "#D0D7DE");
            assert!(fill_style.is_none());
            assert!(outline.is_none());
            assert!(reflection.is_none());
            assert!(soft_edge.is_none());
            assert!(effect_3d.is_none());
        }
        other => panic!("expected shape, got {other:?}"),
    }
    assert!((obj.opacity - 1.0).abs() < 1e-4);
    assert!(obj.shadow.is_none());
    assert!(obj.glow.is_none());
}

#[test]
fn m100_s13b_set_and_reset_default_shape_applies_only_to_new_shapes() {
    let mut h = TestHarness::new(menu_test_course());
    h.idle_frame();
    select_one(&mut h.editor, "shp-1");

    // Before setting: Default shape submenu shows Set as Default Shape and hides Reset Default Shape.
    let before_texts = open_default_shape_submenu(&mut h);
    assert!(
        before_texts
            .iter()
            .any(|l| l.contains("Set as Default Shape")),
        "missing Set as Default Shape: {before_texts:?}"
    );
    assert!(
        !before_texts
            .iter()
            .any(|l| l.contains("Reset Default Shape")),
        "Reset Default Shape must be hidden before setting: {before_texts:?}"
    );

    // Click Set as Default Shape in the submenu.
    let set_pos = h
        .find_text_last("Set as Default Shape")
        .expect("Set as Default Shape button");
    h.click_at(set_pos);
    h.idle_frame();
    assert!(h.editor.session.course.editor.default_shape.is_some());
    assert!(
        h.editor
            .ui
            .status_message
            .as_ref()
            .is_some_and(|(m, _)| m.contains("default shape")),
        "status bar must confirm saving default shape, got {:?}",
        h.editor.ui.status_message
    );

    // After setting: Reset Default Shape is now visible in the Default shape submenu.
    let after_set_texts = open_default_shape_submenu(&mut h);
    assert!(
        after_set_texts
            .iter()
            .any(|l| l.contains("Reset Default Shape")),
        "Reset Default Shape must be shown once default_shape is set: {after_set_texts:?}"
    );
    press_key(&mut h, Key::Escape, Modifiers::NONE);
    h.idle_frame();

    // Place a new shape -> inherits fill, fill_style, outline, reflection, soft_edge,
    // effect_3d, opacity, shadow, glow, and text_style + autofit on inline edit.
    crate::canvas::place_media_now(
        &mut h.editor,
        PlacementTool::Shape(ShapeKind::RoundedRectangle),
        Some(pos2(500.0, 450.0)),
    );
    let new_shape_id = h.editor.selection.object.clone().expect("new shape id");
    let new_shape = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object(&new_shape_id)
        .unwrap()
        .0
        .clone();
    assert_shape_inherits_default_style(&new_shape);

    // Starting inline edit on the new shape inherits default_shape.text_style and autofit.
    crate::canvas::start_inline_edit(&mut h.editor, &new_shape_id);
    h.editor
        .ui
        .inline_edit
        .as_mut()
        .expect("inline edit")
        .buffer = "Styled".to_owned();
    crate::canvas::commit_inline_edit(&mut h.editor);
    let (edited_shape, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object(&new_shape_id)
        .unwrap();
    let ObjectKind::Shape { text: Some(t), .. } = &edited_shape.kind else {
        panic!("expected ShapeText after inline edit");
    };
    assert_eq!(t.style.color.0, "#FFEEAA");
    assert!(t.style.bold);
    assert_eq!(t.autofit, Autofit::Shrink);

    // Place a new text box and a new button -> unchanged by default_shape.
    crate::canvas::place_media_now(
        &mut h.editor,
        PlacementTool::TextBox,
        Some(pos2(300.0, 500.0)),
    );
    h.editor.ui.inline_edit = None;
    let new_txt_id = h.editor.selection.object.clone().expect("new txt id");
    let (new_txt, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object(&new_txt_id)
        .unwrap();
    assert!(matches!(&new_txt.kind, ObjectKind::Text { style, .. } if style.color.0 != "#FFEEAA"));

    crate::canvas::place_media_now(
        &mut h.editor,
        PlacementTool::Button,
        Some(pos2(300.0, 600.0)),
    );
    let new_btn_id = h.editor.selection.object.clone().expect("new btn id");
    let (new_btn, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object(&new_btn_id)
        .unwrap();
    assert!(matches!(&new_btn.kind, ObjectKind::Button { fill, .. } if fill.0 != "#224466"));

    // Existing grp-a is untouched.
    let (grp_a, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object("grp-a")
        .unwrap();
    assert!(matches!(&grp_a.kind, ObjectKind::Shape { fill, .. } if fill.0 == "#CC3344"));

    // Click Reset Default Shape via context menu -> status message + next new shape uses #D0D7DE.
    h.editor.ui.status_message = None;
    select_one(&mut h.editor, "shp-1");
    h.idle_frame();
    let _ = open_default_shape_submenu(&mut h);
    let reset_pos = h
        .find_text_last("Reset Default Shape")
        .expect("Reset Default Shape button");
    h.click_at(reset_pos);
    h.idle_frame();
    assert!(h.editor.session.course.editor.default_shape.is_none());
    assert!(
        h.editor
            .ui
            .status_message
            .as_ref()
            .is_some_and(|(m, _)| m.contains("Reset")),
        "status bar must confirm resetting default shape, got {:?}",
        h.editor.ui.status_message
    );
    crate::canvas::place_media_now(
        &mut h.editor,
        PlacementTool::Shape(ShapeKind::Rectangle),
        Some(pos2(600.0, 450.0)),
    );
    let reset_id = h.editor.selection.object.clone().expect("reset shape id");
    let reset_shp = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object(&reset_id)
        .unwrap()
        .0
        .clone();
    assert_shape_uses_standard_default(&reset_shp);
}

#[test]
fn m100_s13b_default_shape_with_effects_places_state_extra_shape() {
    let mut h = TestHarness::new(menu_test_course());
    h.idle_frame();

    // Capture full default_shape from shp-1 (includes fill_style, outline, reflection,
    // soft_edge, effect_3d, opacity, shadow, glow, text_style, autofit).
    h.editor
        .run(
            "course.set_default_shape",
            json!({ "slide": "s1", "object": "shp-1" }),
        )
        .expect("set_default_shape");
    let ds = h
        .editor
        .session
        .course
        .editor
        .default_shape
        .as_ref()
        .expect("default_shape set");
    assert!(ds.reflection.is_some() && ds.soft_edge.is_some() && ds.effect_3d.is_some());

    // Enter Edit-State Mode on shp-1's hover state and place a shape extra.
    h.editor.enter_edit_state("s1", "shp-1", "hover");
    h.editor.ui.last_error = None;
    crate::canvas::place_media_now(
        &mut h.editor,
        PlacementTool::Shape(ShapeKind::RoundedRectangle),
        Some(pos2(180.0, 160.0)),
    );
    assert!(
        h.editor.ui.last_error.is_none(),
        "placing shape extra with effects in default_shape must succeed, got {:?}",
        h.editor.ui.last_error
    );
    let extra_id = h
        .editor
        .editing_custom_state()
        .and_then(|s| s.selected_extra.clone())
        .expect("newly added state extra selected");
    let (shp, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object("shp-1")
        .unwrap();
    let extra = shp
        .states
        .iter()
        .find(|s| s.name == "hover")
        .expect("hover state")
        .extras
        .iter()
        .find(|e| e.id == extra_id)
        .expect("added shape extra");
    let StateExtraKind::Shape {
        shape,
        fill,
        fill_style,
        outline,
        ..
    } = &extra.kind
    else {
        panic!("expected StateExtraKind::Shape, got {:?}", extra.kind);
    };
    assert_eq!(*shape, ShapeKind::RoundedRectangle);
    assert_eq!(fill.0, "#224466");
    assert!(fill_style.is_some(), "state extra must copy fill_style");
    assert_eq!(
        outline.as_ref().map(|o| o.color.0.as_str()),
        Some("#112233")
    );
    assert!((extra.opacity - 0.75).abs() < 1e-4);
    assert!(extra.shadow.is_some() && extra.glow.is_some());

    // Inline editing the state extra shape inherits default_shape.text_style and autofit.
    crate::canvas::start_inline_edit(&mut h.editor, "shp-1");
    let edit = h
        .editor
        .ui
        .inline_edit
        .as_mut()
        .expect("inline edit on state extra");
    assert_eq!(edit.extra_id.as_deref(), Some(extra_id.as_str()));
    edit.buffer = "Badge".to_owned();
    crate::canvas::commit_inline_edit(&mut h.editor);
    let (shp, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object("shp-1")
        .unwrap();
    let extra_after = shp
        .states
        .iter()
        .find(|s| s.name == "hover")
        .unwrap()
        .extras
        .iter()
        .find(|e| e.id == extra_id)
        .unwrap();
    let StateExtraKind::Shape { text: Some(t), .. } = &extra_after.kind else {
        panic!("expected ShapeText on state extra after inline edit");
    };
    assert_eq!(t.text, "Badge");
    assert_eq!(t.style.color.0, "#FFEEAA");
    assert!(t.style.bold);
    assert_eq!(t.autofit, Autofit::Shrink);

    // Exit Edit-State Mode and verify regular slide placement still gets all effects too.
    h.editor.exit_edit_state();
    crate::canvas::place_media_now(
        &mut h.editor,
        PlacementTool::Shape(ShapeKind::Ellipse),
        Some(pos2(500.0, 400.0)),
    );
    let slide_shape_id = h.editor.selection.object.clone().expect("slide shape");
    let slide_shape = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object(&slide_shape_id)
        .unwrap()
        .0
        .clone();
    assert_shape_inherits_default_style(&slide_shape);
}

fn press_key(h: &mut TestHarness, key: Key, modifiers: Modifiers) {
    h.frame(vec![egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }]);
}

fn assert_popup_fits_720p(h: &mut TestHarness, label: &str, expected_items: &[&str]) {
    let (rect, texts) = foreground_popup_rect_and_texts(h);
    let rect = rect.unwrap_or_else(|| panic!("{label}: foreground popup rect not found"));
    assert!(
        rect.height() <= 720.0 && rect.top() >= 0.0 && rect.bottom() <= 720.0,
        "{label}: popup height/bounds must fit within 720p, got rect={rect:?} (h={})",
        rect.height()
    );
    for item in expected_items {
        assert!(
            texts.iter().any(|t| t.contains(item)),
            "{label}: missing expected item {item:?} in popup texts: {texts:?}"
        );
    }
    let report = h.layout_report(0);
    let off_window: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.starts_with("off-window:"))
        .collect();
    assert!(
        off_window.is_empty(),
        "{label}: popup had off-window findings at 1280x720: {off_window:?}"
    );
}

#[test]
fn m100_s13b_keyboard_shift_f10_opens_menu_and_height_fits_720p() {
    let mut h = TestHarness::new_with_size(menu_test_course(), (1280.0, 720.0));
    h.frame(vec![]);

    // Configure worst-case shape: default_shape is set AND shp-1 has a `selected` state
    // so Selection group + default-shape actions all appear.
    h.editor
        .run(
            "course.set_default_shape",
            json!({ "slide": "s1", "object": "shp-1" }),
        )
        .expect("set_default_shape");
    h.idle_frame();

    // 1. Worst-case selected shape -> Shift+F10 opens full context menu and fits 720p.
    select_one(&mut h.editor, "shp-1");
    open_canvas_menu_with_shift_f10(&mut h);
    assert!(
        egui::Popup::is_any_open(&h.ctx),
        "Shift+F10 must open canvas context menu for selected shape"
    );
    assert_popup_fits_720p(
        &mut h,
        "worst-case shape menu",
        &[
            "Cut",
            "Edit Text",
            "Change Shape",
            "Replace with Picture…",
            "Save as Picture",
            "Selection group",
            "Select all",
        ],
    );
    let (_, shape_texts) = foreground_popup_rect_and_texts(&mut h);
    assert!(
        shape_texts.iter().any(|t| {
            t.contains("Set as Default Shape")
                || t.contains("Reset Default Shape")
                || t.contains("Default shape")
        }),
        "worst-case shape menu missing default shape controls: {shape_texts:?}"
    );
    press_key(&mut h, Key::Escape, Modifiers::NONE);
    h.idle_frame();
    assert!(!egui::Popup::is_any_open(&h.ctx));

    // 2. Worst-case selected picture (with Selected state + media entry) -> fits 720p.
    h.editor
        .media
        .push("media/photo.png".to_owned(), png_bytes(32, 32).into());
    select_one(&mut h.editor, "img-1");
    open_canvas_menu_with_shift_f10(&mut h);
    assert!(
        egui::Popup::is_any_open(&h.ctx),
        "Shift+F10 must open canvas context menu for selected picture"
    );
    assert_popup_fits_720p(
        &mut h,
        "picture menu",
        &[
            "Replace Picture…",
            "Export Picture…",
            "Show in Media Library…",
            "Save as Picture",
            "Selection group",
            "Select all",
        ],
    );
    press_key(&mut h, Key::Escape, Modifiers::NONE);
    h.idle_frame();
    assert!(!egui::Popup::is_any_open(&h.ctx));

    // 3. Empty canvas -> Shift+F10 opens background menu and fits 720p.
    h.editor.selection.clear_objects();
    open_canvas_menu_with_shift_f10(&mut h);
    assert!(
        egui::Popup::is_any_open(&h.ctx),
        "Shift+F10 must open canvas background menu when nothing is selected"
    );
    assert_popup_fits_720p(
        &mut h,
        "empty canvas menu",
        &["Insert Picture…", "Save Slide as Picture", "Select all"],
    );
    press_key(&mut h, Key::Escape, Modifiers::NONE);
    h.idle_frame();
    assert!(!egui::Popup::is_any_open(&h.ctx));

    // 4. Focused slide list (ActiveArea::Navigator) -> Shift+F10 opens slide context menu.
    h.editor.ui.last_active_area = ActiveArea::Navigator;
    press_key(&mut h, Key::F10, Modifiers::SHIFT);
    h.idle_frame();
    assert!(
        egui::Popup::is_any_open(&h.ctx),
        "Shift+F10 must open slide context menu in slide list"
    );
    assert_popup_fits_720p(&mut h, "slide list menu", &["Save Slide as Picture"]);
    press_key(&mut h, Key::Escape, Modifiers::NONE);
    h.idle_frame();
    assert!(!egui::Popup::is_any_open(&h.ctx));

    // 5. Modal dialog blocks Shift+F10 in slide list even if slide list is active.
    h.editor.ui.last_active_area = ActiveArea::Navigator;
    h.editor.ui.publish.open = true;
    h.idle_frame();
    press_key(&mut h, Key::F10, Modifiers::SHIFT);
    h.idle_frame();
    assert!(
        !egui::Popup::is_any_open(&h.ctx),
        "Shift+F10 must not open slide context menu while a modal/dialog blocks edit keys"
    );
    h.editor.ui.publish.open = false;
}
