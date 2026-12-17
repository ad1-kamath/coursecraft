//! M100 s13b: Right-click menus — Save as Picture, Replace with Picture, Insert Picture,
//! Edit Text, Change Shape, Default Shape & keyboard access (`Shift+F10`).

use crate::test_harness::TestHarness;
use crate::{ActiveArea, EditorRequest, PendingImagePick, PlacementTool};
use coursecraft_course::{Course, ObjectKind, ShapeKind};
use egui::{Key, Modifiers, pos2};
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
                                "outline": { "color": "#112233", "width": 3.0 },
                                "text": {
                                    "text": "Hello",
                                    "style": { "color": "#FFEEAA", "size": 24, "bold": true }
                                }
                            },
                            "shadow": { "color": "#000000", "offset_x": 4.0, "offset_y": 4.0, "blur": 8.0 },
                            "frame": { "x": 100, "y": 100, "w": 200, "h": 120 },
                            "states": [{
                                "name": "hover",
                                "fill": "#336699",
                                "text": "Hovered"
                            }]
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
                            "frame": { "x": 100, "y": 360, "w": 160, "h": 120 }
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course")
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
    let sample_png = png_bytes(100, 50);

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

    // Edit Text appears on shape, text box, and button; starts inline edit.
    for id in ["shp-1", "txt-1", "btn-1"] {
        select_one(&mut h.editor, id);
        let labels = collect_menu_labels(&h.ctx, &mut h.editor, crate::menu::show_object_row_menu);
        assert!(
            labels.iter().any(|l| l.contains("Edit Text")),
            "{id} menu missing Edit Text: {labels:?}"
        );
        crate::canvas::start_inline_edit(&mut h.editor, id);
        assert_eq!(
            h.editor.ui.inline_edit.as_ref().map(|e| e.object.as_str()),
            Some(id)
        );
        h.editor.ui.inline_edit = None;
    }

    // Change Shape ▸ appears on shape and changes kind in one undo step.
    select_one(&mut h.editor, "shp-1");
    let labels = collect_menu_labels(&h.ctx, &mut h.editor, crate::menu::show_object_row_menu);
    assert!(
        labels.iter().any(|l| l.contains("Change Shape")),
        "shape menu missing Change Shape: {labels:?}"
    );
    let undo0 = h.editor.session.undo_len();
    h.editor.run(
        "shape.change_kind",
        json!({ "slide": "s1", "object": "shp-1", "shape": "star_5" }),
    );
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
            shape: ShapeKind::Star5,
            ..
        }
    ));
}

#[test]
fn m100_s13b_set_and_reset_default_shape_applies_only_to_new_shapes() {
    let mut h = TestHarness::new(menu_test_course());
    select_one(&mut h.editor, "shp-1");
    let labels = collect_menu_labels(&h.ctx, &mut h.editor, crate::menu::show_object_row_menu);
    assert!(
        labels.iter().any(|l| l.contains("Set as Default Shape")),
        "missing Set as Default Shape: {labels:?}"
    );

    // Set default shape from shp-1.
    h.editor
        .run(
            "course.set_default_shape",
            json!({ "slide": "s1", "object": "shp-1" }),
        )
        .expect("set_default_shape");
    assert!(h.editor.session.course.editor.default_shape.is_some());

    // Place a new shape -> inherits fill, outline, shadow, and text style on inline edit.
    crate::canvas::place_media_now(
        &mut h.editor,
        PlacementTool::Shape(ShapeKind::RoundedRectangle),
        Some(pos2(500.0, 450.0)),
    );
    let new_shape_id = h.editor.selection.object.clone().expect("new shape id");
    let (new_shape, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object(&new_shape_id)
        .unwrap();
    match &new_shape.kind {
        ObjectKind::Shape { fill, outline, .. } => {
            assert_eq!(fill.0, "#224466");
            assert_eq!(
                outline.as_ref().map(|o| o.color.0.as_str()),
                Some("#112233")
            );
        }
        other => panic!("expected shape, got {other:?}"),
    }
    assert!(new_shape.shadow.is_some());

    // Starting inline edit on the new shape inherits default_shape.text_style.
    crate::canvas::start_inline_edit(&mut h.editor, &new_shape_id);
    let edit = h.editor.ui.inline_edit.as_mut().expect("inline edit");
    edit.buffer = "Styled".to_owned();
    crate::canvas::commit_inline_edit(&mut h.editor);
    let (edited_shape, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object(&new_shape_id)
        .unwrap();
    if let ObjectKind::Shape { text: Some(t), .. } = &edited_shape.kind {
        assert_eq!(t.style.color.0, "#FFEEAA");
        assert!(t.style.bold);
    } else {
        panic!("expected ShapeText after inline edit");
    }

    // Place a new text box and a new button -> unchanged by default_shape.
    crate::canvas::place_media_now(
        &mut h.editor,
        PlacementTool::TextBox,
        Some(pos2(300.0, 500.0)),
    );
    let new_txt_id = h.editor.selection.object.clone().expect("new txt id");
    let (new_txt, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object(&new_txt_id)
        .unwrap();
    if let ObjectKind::Text { style, .. } = &new_txt.kind {
        assert_ne!(style.color.0, "#FFEEAA");
    }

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
    if let ObjectKind::Button { fill, .. } = &new_btn.kind {
        assert_ne!(fill.0, "#224466");
    }

    // Existing grp-a is untouched.
    let (grp_a, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object("grp-a")
        .unwrap();
    if let ObjectKind::Shape { fill, .. } = &grp_a.kind {
        assert_eq!(fill.0, "#CC3344");
    }

    // Reset Default Shape -> next new shape uses standard #D0D7DE fill.
    h.editor
        .run("course.set_default_shape", json!({ "style": null }))
        .expect("reset default shape");
    assert!(h.editor.session.course.editor.default_shape.is_none());
    crate::canvas::place_media_now(
        &mut h.editor,
        PlacementTool::Shape(ShapeKind::Rectangle),
        Some(pos2(600.0, 450.0)),
    );
    let reset_id = h.editor.selection.object.clone().expect("reset shape id");
    let (reset_shp, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object(&reset_id)
        .unwrap();
    if let ObjectKind::Shape { fill, .. } = &reset_shp.kind {
        assert_eq!(fill.0, "#D0D7DE");
    }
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

#[test]
fn m100_s13b_keyboard_shift_f10_opens_menu_and_height_fits_720p() {
    let mut h = TestHarness::new_with_size(menu_test_course(), (1280.0, 720.0));
    h.frame(vec![]);

    // 1. Selected shape -> Shift+F10 opens context menu and fits within 720 px height.
    h.editor.ui.last_active_area = ActiveArea::Canvas;
    select_one(&mut h.editor, "shp-1");
    press_key(&mut h, Key::F10, Modifiers::SHIFT);
    assert!(
        egui::Popup::is_any_open(&h.ctx),
        "Shift+F10 must open canvas context menu for selected shape"
    );
    let shapes = h.frame_shapes(vec![]);
    let mut menu_bottom = 0.0_f32;
    let mut menu_top = f32::MAX;
    for c in &shapes {
        if let egui::Shape::Text(t) = &c.shape
            && t.galley.text().contains("Save as Picture")
        {
            menu_top = menu_top.min(t.pos.y);
            menu_bottom = menu_bottom.max(t.pos.y + t.galley.size().y);
        }
    }
    assert!(menu_bottom > 0.0, "Save as Picture item must be visible");
    assert!(
        menu_bottom <= 720.0 && menu_top >= 0.0,
        "object context menu must fit within 720p: top={menu_top}, bottom={menu_bottom}"
    );
    // Close menu with Escape.
    press_key(&mut h, Key::Escape, Modifiers::NONE);
    assert!(!egui::Popup::is_any_open(&h.ctx));

    // 2. Selected picture -> Shift+F10 opens menu.
    h.editor.ui.last_active_area = ActiveArea::Canvas;
    select_one(&mut h.editor, "img-1");
    press_key(&mut h, Key::F10, Modifiers::SHIFT);
    assert!(
        egui::Popup::is_any_open(&h.ctx),
        "Shift+F10 must open canvas context menu for selected picture"
    );
    press_key(&mut h, Key::Escape, Modifiers::NONE);

    // 3. Empty canvas -> Shift+F10 opens background menu.
    h.editor.ui.last_active_area = ActiveArea::Canvas;
    h.editor.selection.clear_objects();
    press_key(&mut h, Key::F10, Modifiers::SHIFT);
    assert!(
        egui::Popup::is_any_open(&h.ctx),
        "Shift+F10 must open canvas background menu when nothing is selected"
    );
}
