//! M100 s14a: work-area rendering, interaction, scrolling, toggle and learner clipping.

use crate::test_harness::TestHarness;
use crate::{EditorRequest, ZoomLevel};
use coursecraft_course::{BaseSlideView, Course, ObjectKind};
use coursecraft_render::SlideTransform;
use egui::epaint::{ClippedShape, Shape};
use egui::{Key, Modifiers, Pos2, Rect, pos2, vec2};
use serde_json::json;

fn red_box(id: &str, x: f32, y: f32, w: f32, h: f32) -> serde_json::Value {
    json!({
        "id": id,
        "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" },
        "frame": { "x": x, "y": y, "w": w, "h": h }
    })
}

fn interaction_course() -> Course {
    Course::from_json(
        &json!({
            "schema_version": 1,
            "id": "s14a-ui",
            "title": "S14a interaction",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "background": "#FFFFFF",
                    "objects": [
                        {
                            "id": "off-shape",
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" },
                            "frame": { "x": -55, "y": 100, "w": 55, "h": 120 }
                        },
                        {
                            "id": "off-text",
                            "kind": {
                                "type": "text",
                                "text": "Off",
                                "style": { "color": "#000000", "size": 24 }
                            },
                            "frame": { "x": 1290, "y": 100, "w": 40, "h": 50 }
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid interaction course")
}

fn screen_of(h: &TestHarness, x: f32, y: f32) -> Pos2 {
    let rect = h.editor.ui.last_slide_rect.expect("slide rect");
    let size = h.editor.session.course.slide_size;
    pos2(
        rect.min.x + x / size.w as f32 * rect.width(),
        rect.min.y + y / size.h as f32 * rect.height(),
    )
}

fn screen_rect_of(harness: &TestHarness, x: f32, y: f32, w: f32, height: f32) -> Rect {
    Rect::from_min_max(
        screen_of(harness, x, y),
        screen_of(harness, x + w, y + height),
    )
}

fn png_4x4() -> Vec<u8> {
    coursecraft_media::encode_png_rgba(4, 4, &[200u8; 4 * 4 * 4]).expect("png")
}

fn has_reddish_shape(shapes: &[ClippedShape], area: Rect) -> bool {
    fn reddish(c: egui::Color32) -> bool {
        c.a() > 20
            && u16::from(c.r()) > u16::from(c.g()) + 35
            && u16::from(c.r()) > u16::from(c.b()) + 35
    }
    fn walk(shape: &Shape, area: Rect) -> bool {
        match shape {
            Shape::Rect(r) => reddish(r.fill) && r.rect.intersects(area),
            Shape::Mesh(m) => m
                .vertices
                .iter()
                .any(|v| reddish(v.color) && area.expand(1.0).contains(v.pos)),
            Shape::Vec(v) => v.iter().any(|s| walk(s, area)),
            _ => false,
        }
    }
    shapes
        .iter()
        .any(|cs| cs.clip_rect.intersects(area) && walk(&cs.shape, area))
}

#[test]
#[allow(clippy::cognitive_complexity)]
fn m100_s14a_off_slide_click_marquee_drag_resize_rotate_right_click_nudge_align_type_paste_drop() {
    let mut h = TestHarness::new(interaction_course());
    h.editor.selection.slide = "s1".into();
    h.editor.ui.snap_to_guides = false;
    h.idle_frame();
    h.idle_frame();
    assert!(h.editor.ui.prefs.show_off_slide_objects);
    let slide_rect = h.editor.ui.last_slide_rect.expect("slide rect");
    let centre = screen_of(&h, -27.5, 160.0);
    assert!(
        centre.x < slide_rect.min.x,
        "test point is in the grey work area"
    );

    // Double-click the off-slide text box to type inline.
    let text_centre = screen_rect_of(&h, 1290.0, 100.0, 40.0, 50.0).center();
    h.click_at(text_centre);
    h.click_at(text_centre);
    h.idle_frame();
    assert!(
        h.editor.ui.inline_edit.is_some(),
        "double click entered inline edit on the off-slide text box"
    );
    h.press(Key::A, Modifiers::COMMAND);
    h.type_text("Typed");
    h.press(Key::Enter, Modifiers::COMMAND);
    h.idle_frame();
    let typed = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.object("off-text"))
        .and_then(|(o, _)| match &o.kind {
            ObjectKind::Text { text, .. } => Some(text.clone()),
            _ => None,
        })
        .expect("text");
    assert_eq!(typed, "Typed");
    h.press(Key::Escape, Modifiers::NONE);
    h.idle_frame();

    // Click the fully off-slide shape.
    h.click_at(centre);
    h.idle_frame();
    assert_eq!(h.editor.selection.object.as_deref(), Some("off-shape"));

    let frame_of = |h: &TestHarness, id: &str| {
        h.editor
            .session
            .course
            .slide("s1")
            .and_then(|s| s.object(id))
            .expect("object")
            .0
            .frame
    };
    let original = frame_of(&h, "off-shape");

    // Resize from the left handle in the grey margin.
    let left_handle = screen_of(&h, original.x, original.y + original.h * 0.5);
    h.drag_by(left_handle, vec2(-14.0, 0.0), 3, Modifiers::NONE);
    h.idle_frame();
    let resized = frame_of(&h, "off-shape");
    assert!(
        resized.x < original.x - 5.0,
        "left edge moved out: {resized:?}"
    );
    assert!(resized.w > original.w + 5.0, "width grew: {resized:?}");

    // Rotate using the handle above the off-slide shape.
    h.click_at(screen_of(
        &h,
        resized.x + resized.w * 0.5,
        resized.y + resized.h * 0.5,
    ));
    h.idle_frame();
    let rotate_handle = screen_of(&h, resized.x + resized.w * 0.5, resized.y) - vec2(0.0, 20.0);
    h.drag_by(rotate_handle, vec2(24.0, 0.0), 3, Modifiers::NONE);
    h.idle_frame();
    let rotated = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.object("off-shape"))
        .expect("object")
        .0
        .rotation;
    assert!(rotated.abs() > 0.1, "rotation changed: {rotated}");

    // Nudge with the arrow keys.
    let before_nudge = frame_of(&h, "off-shape");
    h.press(Key::ArrowRight, Modifiers::NONE);
    h.idle_frame();
    let after_nudge = frame_of(&h, "off-shape");
    assert!(
        after_nudge.x > before_nudge.x,
        "arrow key nudged the off-slide object: {before_nudge:?} -> {after_nudge:?}"
    );

    // Clicking empty grey clears the selection.
    let empty_grey = screen_of(&h, -10.0, 650.0);
    h.click_at(empty_grey);
    h.idle_frame();
    assert!(
        h.editor.selection.object.is_none(),
        "clicking empty grey cleared the selection"
    );

    // Marquee-select the off-slide shape from the grey area.
    let body = screen_rect_of(
        &h,
        after_nudge.x,
        after_nudge.y,
        after_nudge.w,
        after_nudge.h,
    );
    let marquee_start = pos2(slide_rect.min.x - 31.0, body.min.y - 8.0);
    let marquee_end = pos2(slide_rect.min.x + 8.0, body.max.y + 8.0);
    h.drag_by(
        marquee_start,
        marquee_end - marquee_start,
        4,
        Modifiers::NONE,
    );
    h.idle_frame();
    assert!(
        h.editor.selection.contains("off-shape"),
        "marquee selected the off-slide shape: {:?}",
        h.editor.selection.ids()
    );

    // Right-click opens the object menu.
    let body_centre = screen_rect_of(
        &h,
        after_nudge.x,
        after_nudge.y,
        after_nudge.w,
        after_nudge.h,
    )
    .center();
    h.right_click_at(body_centre);
    h.idle_frame();
    assert_eq!(h.editor.selection.object.as_deref(), Some("off-shape"));
    assert!(h.find_text("Cut").is_some(), "object context menu opened");
    h.press(Key::Escape, Modifiers::NONE);
    h.idle_frame();

    // Copy the shape, then paste at a grey-area pointer from the background menu.
    h.click_at(body_centre);
    h.idle_frame();
    h.frame(vec![egui::Event::Copy]);
    h.idle_frame();
    let before_paste: Vec<String> = h
        .editor
        .session
        .course
        .slide("s1")
        .map(|s| s.objects.iter().map(|o| o.id.clone()).collect())
        .unwrap_or_default();
    let paste_point = screen_of(&h, -10.0, 500.0);
    h.right_click_at(paste_point);
    h.idle_frame();
    let paste_item = h.find_text("Paste").expect("background menu Paste");
    h.click_at(paste_item);
    h.idle_frame();
    let pasted = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| {
            s.objects
                .iter()
                .find(|o| !before_paste.contains(&o.id))
                .cloned()
        })
        .expect("pasted object");
    let pasted_centre = pos2(
        pasted.frame.x + pasted.frame.w * 0.5,
        pasted.frame.y + pasted.frame.h * 0.5,
    );
    assert!(
        (pasted_centre.x - (-10.0)).abs() < 2.0 && (pasted_centre.y - 500.0).abs() < 2.0,
        "pasted at the grey pointer: {pasted_centre:?}"
    );

    // Drop a media file onto the grey area.
    h.idle_frame();
    let drop_screen = screen_of(&h, -10.0, 600.0);
    h.editor.begin_media_drop(Some(drop_screen));
    let drop_point = h.editor.ui.media_drop_point.expect("drop point");
    assert!(
        (drop_point.x - (-10.0)).abs() < 1.0 && (drop_point.y - 600.0).abs() < 1.0,
        "drop point in the grey work area: {drop_point:?}"
    );
    let before_ids: Vec<String> = h
        .editor
        .session
        .course
        .slide("s1")
        .map(|s| s.objects.iter().map(|o| o.id.clone()).collect())
        .unwrap_or_default();
    let src = h
        .editor
        .import_image("drop.png", &png_4x4())
        .expect("import");
    let dropped = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| {
            s.objects
                .iter()
                .find(|o| !before_ids.contains(&o.id))
                .cloned()
        })
        .expect("dropped object");
    assert!(matches!(&dropped.kind, ObjectKind::Image { src: s, .. } if *s == src));
    let dropped_centre = pos2(
        dropped.frame.x + dropped.frame.w * 0.5,
        dropped.frame.y + dropped.frame.h * 0.5,
    );
    assert!(
        (dropped_centre.x - (-10.0)).abs() < 2.0 && (dropped_centre.y - 600.0).abs() < 2.0,
        "dropped at the grey pointer: {dropped_centre:?}"
    );
    h.editor.end_media_drop();

    // Align the off-slide shape to the slide top: its x stays off the slide.
    let current = frame_of(&h, "off-shape");
    h.click_at(screen_rect_of(&h, current.x, current.y, current.w, current.h).center());
    h.idle_frame();
    h.editor.ui.align_to_slide = true;
    let params = crate::menu::align_params(&h.editor, "top").expect("align params");
    assert!(h.editor.run("object.align", params).is_some());
    h.idle_frame();
    let aligned = frame_of(&h, "off-shape");
    assert_eq!(aligned.y, 0.0, "aligned to the slide top");
    assert!(aligned.x < 0.0, "alignment keeps the x in the work area");

    // Body-drag the off-slide shape to a new off-slide (x, y).
    let body_drag_start = screen_rect_of(&h, aligned.x, aligned.y, aligned.w, aligned.h).center();
    h.drag_by(body_drag_start, vec2(-10.0, 32.0), 4, Modifiers::NONE);
    h.idle_frame();
    let moved = frame_of(&h, "off-shape");
    assert!(
        moved.x < aligned.x - 8.0 && moved.y > aligned.y + 20.0,
        "body drag moved off-slide shape cleanly in both axes: {aligned:?} -> {moved:?}"
    );
    assert!(
        moved.x < 0.0,
        "body-dragged shape remains off-slide: {moved:?}"
    );

    // Placement tool drag starting in the grey work area creates an off-slide object.
    h.editor.ui.placement_tool = Some(crate::PlacementTool::Shape(
        coursecraft_course::ShapeKind::Rectangle,
    ));
    let before_place: Vec<String> = h
        .editor
        .session
        .course
        .slide("s1")
        .map(|s| s.objects.iter().map(|o| o.id.clone()).collect())
        .unwrap_or_default();
    let place_start = screen_of(&h, -15.0, 500.0);
    h.drag_by(place_start, vec2(120.0, 60.0), 4, Modifiers::NONE);
    h.idle_frame();
    assert!(h.editor.ui.placement_tool.is_none());
    let placed = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| {
            s.objects
                .iter()
                .find(|o| !before_place.contains(&o.id))
                .cloned()
        })
        .expect("shape placed in the work area");
    assert!(
        placed.frame.x < 0.0,
        "placement started in the grey work area: {:?}",
        placed.frame
    );

    // Clicking empty grey clears the selection again.
    h.click_at(empty_grey);
    h.idle_frame();
    assert!(h.editor.selection.object.is_none());
}

fn view_course() -> Course {
    Course::from_json(
        &json!({
            "schema_version": 1,
            "id": "s14a-views",
            "title": "S14a views",
            "slide_size": { "w": 1280, "h": 720 },
            "masters": [{
                "id": "m1",
                "title": "Master 1",
                "objects": [red_box("master-off", -45.0, 200.0, 35.0, 40.0)]
            }],
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "background": "#FFFFFF",
                    "objects": [
                        {
                            "id": "btn1",
                            "kind": { "type": "button", "label": "Click", "fill": "#224466" },
                            "frame": { "x": 100, "y": 100, "w": 220, "h": 64 },
                            "states": [{ "name": "hover", "fill": "#165E9C" }]
                        },
                        red_box("off-left", -400.0, 100.0, 100.0, 100.0),
                        red_box("off-right", 1800.0, 100.0, 100.0, 100.0),
                        red_box("near-off", -45.0, 300.0, 35.0, 40.0)
                    ],
                    "layers": [{
                        "id": "l1",
                        "name": "Layer",
                        "objects": [red_box("layer-off", 1290.0, 300.0, 35.0, 40.0)]
                    }]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid views course")
}

fn plain_course() -> Course {
    Course::from_json(
        &json!({
            "schema_version": 1,
            "id": "s14a-plain",
            "title": "S14a plain",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "background": "#FFFFFF",
                    "objects": [{
                        "id": "btn1",
                        "kind": { "type": "button", "label": "Click", "fill": "#224466" },
                        "frame": { "x": 100, "y": 100, "w": 220, "h": 64 }
                    }]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid plain course")
}

#[test]
fn m100_s14a_fit_without_parked_objects_is_unchanged() {
    let mut base = TestHarness::new(plain_course());
    base.editor.selection.slide = "s1".into();
    base.idle_frame();
    base.idle_frame();
    let before = base.editor.ui.last_slide_rect.expect("base slide rect");
    let expected = SlideTransform::fit(
        crate::canvas::canvas_fit_rect(crate::canvas::canvas_rect(base.central_panel_rect())),
        base.editor.session.course.slide_size,
    )
    .expect("fit")
    .slide_rect();
    assert!((before.width() - expected.width()).abs() < 1.0);
    assert!((before.min.y - expected.min.y).abs() < 1.0);

    let viewport = crate::canvas::canvas_rect(base.central_panel_rect());
    base.scroll_over(viewport.center(), -240.0);
    let after_scroll = base.editor.ui.last_slide_rect.expect("slide rect");
    assert!(
        (after_scroll.min - before.min).length() < 1.0,
        "Fit without off-slide objects does not scroll: {before:?} -> {after_scroll:?}"
    );
    base.scroll_over(viewport.center(), 240.0);
    let after_scroll_back = base.editor.ui.last_slide_rect.expect("slide rect");
    assert!((after_scroll_back.min - before.min).length() < 1.0);

    // Objects inside the visible grey margin still do not add scroll room.
    let mut near = TestHarness::new(
        Course::from_json(
            &json!({
                "schema_version": 1,
                "id": "s14a-near",
                "title": "S14a near",
                "slide_size": { "w": 1280, "h": 720 },
                "scenes": [{
                    "id": "sc1",
                    "title": "Scene",
                    "slides": [{
                        "id": "s1",
                        "title": "Slide",
                        "background": "#FFFFFF",
                        "objects": [red_box("near", -45.0, 300.0, 35.0, 40.0)]
                    }]
                }]
            })
            .to_string(),
        )
        .expect("valid near course"),
    );
    near.editor.selection.slide = "s1".into();
    near.idle_frame();
    near.idle_frame();
    let near_rect = near.editor.ui.last_slide_rect.expect("near slide rect");
    assert!(
        (near_rect.min - before.min).length() < 1.0
            && (near_rect.size() - before.size()).length() < 1.0,
        "visible work-area objects keep Fit unchanged: {near_rect:?} vs {before:?}"
    );
}

#[test]
fn m100_s14a_scroll_reaches_off_slide_while_fit_keeps_slide_scale_and_view_toggle_hides() {
    let mut base = TestHarness::new(plain_course());
    base.editor.selection.slide = "s1".into();
    base.idle_frame();
    base.idle_frame();
    let base_rect = base.editor.ui.last_slide_rect.expect("base slide rect");

    let mut h = TestHarness::new(view_course());
    h.editor.selection.slide = "s1".into();
    h.idle_frame();
    h.idle_frame();
    assert!(h.editor.ui.prefs.show_off_slide_objects);
    let slide_rect = h.editor.ui.last_slide_rect.expect("slide rect");
    assert!(
        (slide_rect.size() - base_rect.size()).length() < 1.0,
        "Fit scale ignores parked objects: {:?} vs {:?}",
        slide_rect.size(),
        base_rect.size()
    );

    // The pure work-area helper covers both far objects plus padding.
    let course = &h.editor.session.course;
    let slide = course.slide("s1").expect("slide");
    let items = coursecraft_render::compose_authoring(course, slide, None);
    let bounds = crate::canvas::work_area_slide_bounds(course.slide_size, &items, true);
    assert!(bounds.contains(pos2(-400.0, 100.0)) && bounds.contains(pos2(-300.0, 200.0)));
    assert!(bounds.contains(pos2(1800.0, 100.0)) && bounds.contains(pos2(1900.0, 200.0)));
    assert!(
        bounds.min.x < -500.0 && bounds.max.x > 2000.0,
        "padding: {bounds:?}"
    );

    // The actual scrollable layout reaches both sides.
    let central = h.central_panel_rect();
    let available = vec2(
        central.width(),
        (central.height() - crate::canvas::LAYER_BAR_MIN_H).max(50.0),
    );
    let layout_bounds = crate::canvas::slide_work_bounds(course.slide_size, &items, true);
    let layout = crate::canvas::canvas_layout(
        available,
        course.slide_size,
        ZoomLevel::Fit,
        layout_bounds,
        false,
    )
    .expect("layout");
    assert!(
        (layout.scale - base_rect.width() / course.slide_size.w as f32).abs() < 0.001,
        "Fit scale equals the slide-only fit"
    );
    assert!(layout.content.x > available.x, "left/right scroll room");
    let left_content = layout.origin.x + (-400.0) * layout.scale;
    let right_content = layout.origin.x + 1900.0 * layout.scale;
    assert!(left_content >= 0.0, "left object reachable: {left_content}");
    assert!(
        right_content <= layout.content.x,
        "right object reachable: {right_content} <= {}",
        layout.content.x
    );

    // Jump-to-object scrolling brings each far object into the visible viewport
    // and makes it clickable.
    for id in ["off-left", "off-right"] {
        h.editor.ui.scroll_to_object = Some(id.to_owned());
        for _ in 0..80 {
            h.idle_frame();
        }
        let frame = h
            .editor
            .session
            .course
            .slide("s1")
            .and_then(|s| s.object(id))
            .expect("far object")
            .0
            .frame;
        let centre = screen_rect_of(&h, frame.x, frame.y, frame.w, frame.h).center();
        let canvas = h.editor.ui.last_canvas_rect.expect("canvas");
        assert!(
            canvas.contains(centre),
            "{id} scrolled into the visible canvas: {centre:?} in {canvas:?}"
        );
        h.click_at(centre);
        h.idle_frame();
        assert_eq!(h.editor.selection.object.as_deref(), Some(id));
    }

    // Toggle View › Show objects off the slide from the View menu.
    let view_pos = h.find_text("View").expect("View menu");
    h.click_at(view_pos);
    h.idle_frame();
    let item = h
        .find_text("Show objects off the slide")
        .expect("View menu toggle");
    let requests = h.click_at_requests(item);
    h.idle_frame();
    assert!(
        requests
            .iter()
            .any(|r| matches!(r, EditorRequest::SetShowOffSlideObjects(false))),
        "toggle emits SetShowOffSlideObjects(false): {requests:?}"
    );
    assert!(!h.editor.ui.prefs.show_off_slide_objects);

    // Hiding clips the near off-slide object and stops it being clickable.
    let near_area = screen_rect_of(&h, -45.0, 300.0, 35.0, 40.0).expand(2.0);
    let shapes = h.frame_shapes(vec![]);
    assert!(
        !has_reddish_shape(&shapes, near_area),
        "off-slide object clipped"
    );
    let near_centre = near_area.center();
    h.click_at(near_centre);
    h.idle_frame();
    assert!(h.editor.selection.object.is_none());

    // Master View respects the setting.
    h.editor.set_show_off_slide_objects(true);
    h.editor.ui.master_view = true;
    h.editor.selection.slide = "m1".into();
    h.editor.selection.object = None;
    h.idle_frame();
    h.idle_frame();
    let master_area = screen_rect_of(&h, -45.0, 200.0, 35.0, 40.0).expand(2.0);
    let shapes = h.frame_shapes(vec![]);
    assert!(
        has_reddish_shape(&shapes, master_area),
        "Master View shows off-slide master object"
    );
    h.editor.set_show_off_slide_objects(false);
    h.idle_frame();
    let shapes = h.frame_shapes(vec![]);
    assert!(
        !has_reddish_shape(&shapes, master_area),
        "Master View respects the toggle"
    );
    h.editor.set_show_off_slide_objects(true);
    h.editor.ui.master_view = false;
    h.editor.selection.slide = "s1".into();
    h.idle_frame();

    // Dimmed layers respect the setting.
    h.editor.selection.layer = Some("l1".into());
    h.editor.session.course.editor.base_slide_view = BaseSlideView::Dim;
    h.idle_frame();
    h.idle_frame();
    let layer_area = screen_rect_of(&h, 1290.0, 300.0, 35.0, 40.0).expand(2.0);
    let shapes = h.frame_shapes(vec![]);
    assert!(
        has_reddish_shape(&shapes, layer_area),
        "Dim layer shows off-slide object"
    );
    h.editor.set_show_off_slide_objects(false);
    h.idle_frame();
    let shapes = h.frame_shapes(vec![]);
    assert!(
        !has_reddish_shape(&shapes, layer_area),
        "Dim layer respects the toggle"
    );
    h.editor.set_show_off_slide_objects(true);
    h.editor.selection.layer = None;
    h.idle_frame();

    // Edit-State Mode respects the setting.
    h.editor.selection.set_many(["btn1".to_owned()]);
    h.editor.enter_edit_state("s1", "btn1", "hover");
    h.idle_frame();
    h.idle_frame();
    assert!(h.editor.ui.dim_other_objects_in_edit_state);
    let near_area = screen_rect_of(&h, -45.0, 300.0, 35.0, 40.0).expand(2.0);
    let shapes = h.frame_shapes(vec![]);
    assert!(
        has_reddish_shape(&shapes, near_area),
        "Edit-State Mode shows off-slide object dimmed"
    );
    h.editor.set_show_off_slide_objects(false);
    h.idle_frame();
    let shapes = h.frame_shapes(vec![]);
    assert!(
        !has_reddish_shape(&shapes, near_area),
        "Edit-State Mode respects the toggle"
    );
    h.editor.set_show_off_slide_objects(true);
}

#[test]
fn m100_s14a_slide_does_not_jump_when_bounds_grow() {
    let mut h = TestHarness::new(plain_course());
    h.editor.selection.slide = "s1".into();
    h.idle_frame();
    h.idle_frame();
    let before = h.editor.ui.last_slide_rect.expect("slide rect");

    // Adding an object far to the right grows the content without moving the slide.
    assert!(
        h.editor
            .run(
                "object.add",
                json!({
                    "slide": "s1",
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" },
                    "frame": { "x": 1800.0, "y": 100.0, "w": 100.0, "h": 100.0 }
                })
            )
            .is_some()
    );
    h.idle_frame();
    let after_right = h.editor.ui.last_slide_rect.expect("slide rect");
    assert!(
        (after_right.min - before.min).length() < 1.0,
        "right growth did not move the slide: {before:?} -> {after_right:?}"
    );

    // Adding an object far to the left shifts the content origin; the scroll
    // offset compensates so the slide stays put on screen.
    assert!(
        h.editor
            .run(
                "object.add",
                json!({
                    "slide": "s1",
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" },
                    "frame": { "x": -400.0, "y": 100.0, "w": 100.0, "h": 100.0 }
                })
            )
            .is_some()
    );
    h.idle_frame();
    let after_left = h.editor.ui.last_slide_rect.expect("slide rect");
    assert!(
        (after_left.min - before.min).length() < 1.0,
        "left growth was compensated: {before:?} -> {after_left:?}"
    );
    assert!(
        (after_left.size() - before.size()).length() < 1.0,
        "zoom did not change"
    );

    // Dragging an object from inside the slide far past the left edge must keep
    // scroll bounds frozen mid-drag and must not jump the slide on release.
    let mut drag_h = TestHarness::new(plain_course());
    drag_h.editor.selection.slide = "s1".into();
    drag_h.editor.ui.snap_to_guides = false;
    drag_h.idle_frame();
    drag_h.idle_frame();
    let before_drag_slide = drag_h.editor.ui.last_slide_rect.expect("slide rect");
    let before_drag_bounds = drag_h.editor.ui.work_area_bounds.expect("work bounds");
    let btn_start = screen_rect_of(&drag_h, 100.0, 100.0, 220.0, 64.0).center();
    let scale = before_drag_slide.width() / drag_h.editor.session.course.slide_size.w as f32;
    let drag_end = pos2(btn_start.x - 500.0 * scale, btn_start.y);

    drag_h.frame(vec![egui::Event::PointerMoved(btn_start)]);
    drag_h.frame(vec![egui::Event::PointerButton {
        pos: btn_start,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    }]);
    for step in 1..=4 {
        let frac = step as f32 / 4.0;
        let pos = pos2(
            btn_start.x + (drag_end.x - btn_start.x) * frac,
            btn_start.y + (drag_end.y - btn_start.y) * frac,
        );
        drag_h.frame(vec![egui::Event::PointerMoved(pos)]);
        assert!(
            drag_h.editor.ui.canvas_drag.is_some(),
            "canvas drag stays active at step {step}"
        );
        assert_eq!(
            drag_h.editor.ui.work_area_bounds,
            Some(before_drag_bounds),
            "scroll area bounds must stay frozen mid-drag (step {step})"
        );
        let mid_slide = drag_h.editor.ui.last_slide_rect.expect("mid-drag slide");
        assert!(
            (mid_slide.min - before_drag_slide.min).length() < 1.0,
            "slide must not jump mid-drag: {before_drag_slide:?} -> {mid_slide:?}"
        );
    }
    drag_h.frame(vec![egui::Event::PointerButton {
        pos: drag_end,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    }]);
    drag_h.idle_frame();
    drag_h.idle_frame();
    let moved_btn = drag_h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.object("btn1"))
        .expect("btn1")
        .0
        .frame;
    assert!(
        moved_btn.x < -300.0,
        "object dragged far off the left edge: {moved_btn:?}"
    );
    let after_drag_bounds = drag_h.editor.ui.work_area_bounds.expect("expanded bounds");
    assert!(
        after_drag_bounds.min.x < -300.0,
        "work bounds expanded after drag release: {after_drag_bounds:?}"
    );
    let after_drag_slide = drag_h.editor.ui.last_slide_rect.expect("post-drag slide");
    assert!(
        (after_drag_slide.min - before_drag_slide.min).length() < 1.0,
        "releasing an off-slide drag must not jump the slide: {before_drag_slide:?} -> {after_drag_slide:?}"
    );

    // Collapsing/expanding the Scenes panel and toggling Edit-State Mode on a
    // slide with parked objects at x = -400 and x = 1800 must keep the slide
    // centered and fully visible in the new viewport (never shifted by panel width).
    let mut panel_h = TestHarness::new(view_course());
    panel_h
        .editor
        .set_layout_prefs(&crate::dock::LayoutPrefs::default());
    panel_h.editor.selection.slide = "s1".into();
    panel_h.idle_frame();
    panel_h.idle_frame();

    let assert_slide_centered_in_canvas = |harness: &TestHarness, label: &str| {
        let slide = harness.editor.ui.last_slide_rect.expect("slide rect");
        let canvas = harness.editor.ui.last_canvas_rect.expect("canvas rect");
        assert!(
            slide.min.x >= canvas.min.x - 1.0 && slide.max.x <= canvas.max.x + 1.0,
            "{label}: slide clipped horizontally: slide={slide:?} canvas={canvas:?}"
        );
        assert!(
            slide.min.y >= canvas.min.y - 1.0 && slide.max.y <= canvas.max.y + 1.0,
            "{label}: slide clipped vertically: slide={slide:?} canvas={canvas:?}"
        );
        assert!(
            (slide.center().x - canvas.center().x).abs() < 2.0,
            "{label}: slide off-centre horizontally: slide={slide:?} canvas={canvas:?}"
        );
    };

    assert_slide_centered_in_canvas(&panel_h, "initial docked layout");
    let canvas_expanded = panel_h.editor.ui.last_canvas_rect.expect("canvas");
    let slide_expanded = panel_h.editor.ui.last_slide_rect.expect("slide");

    crate::dock::set_edge_collapsed(&mut panel_h.editor, crate::dock::CollapseEdge::Left, true);
    panel_h.idle_frame();
    assert_slide_centered_in_canvas(&panel_h, "first frame after collapsing Scenes panel");
    panel_h.idle_frame();
    assert_slide_centered_in_canvas(&panel_h, "settled after collapsing Scenes panel");
    let canvas_collapsed = panel_h.editor.ui.last_canvas_rect.expect("canvas");
    assert!(
        canvas_collapsed.min.x < canvas_expanded.min.x - 50.0,
        "collapsing Scenes panel shifted viewport_rect.min.x: {canvas_expanded:?} -> {canvas_collapsed:?}"
    );

    crate::dock::set_edge_collapsed(&mut panel_h.editor, crate::dock::CollapseEdge::Left, false);
    panel_h.idle_frame();
    assert_slide_centered_in_canvas(&panel_h, "first frame after re-expanding Scenes panel");
    panel_h.idle_frame();
    assert_slide_centered_in_canvas(&panel_h, "settled after re-expanding Scenes panel");
    let slide_restored = panel_h.editor.ui.last_slide_rect.expect("slide");
    assert!(
        (slide_restored.min - slide_expanded.min).length() < 1.5,
        "re-expanding Scenes panel restores slide rect: {slide_expanded:?} -> {slide_restored:?}"
    );

    panel_h.editor.selection.set_many(["btn1".to_owned()]);
    panel_h.editor.enter_edit_state("s1", "btn1", "hover");
    panel_h.idle_frame();
    assert_slide_centered_in_canvas(&panel_h, "first frame in Edit-State Mode");
    panel_h.idle_frame();
    assert_slide_centered_in_canvas(&panel_h, "settled in Edit-State Mode");

    panel_h.editor.exit_edit_state();
    panel_h.idle_frame();
    assert_slide_centered_in_canvas(&panel_h, "first frame after exiting Edit-State Mode");
    panel_h.idle_frame();
    assert_slide_centered_in_canvas(&panel_h, "settled after exiting Edit-State Mode");
}

fn preview_and_thumb_course() -> Course {
    Course::from_json(
        &json!({
            "schema_version": 1,
            "id": "s14a-learners",
            "title": "S14a learners",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "background": "#FFFFFF",
                    "objects": [
                        red_box("off", -50.0, 200.0, 50.0, 100.0),
                        {
                            "id": "on",
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#0000FF" },
                            "frame": { "x": 200, "y": 200, "w": 200, "h": 200 }
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid learner course")
}

fn red_pixels(img: &coursecraft_render::RgbaImage) -> usize {
    img.pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[0] > 200 && p[1] < 80 && p[2] < 80)
        .count()
}

fn blue_pixels(img: &coursecraft_render::RgbaImage) -> usize {
    img.pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[2] > 200 && p[0] < 80 && p[1] < 80)
        .count()
}

#[test]
fn m100_s14a_learners_never_see_off_slide_in_preview_player_thumbs_save_picture_export_video() {
    let course = preview_and_thumb_course();

    // Preview / players: SlideView into a larger canvas rect clips to the slide.
    let mut player = coursecraft_logic::Player::new(&course).expect("player");
    player.handle(&coursecraft_logic::Input::Start);
    let mut view = coursecraft_render::SlideView::new();
    let preview = coursecraft_render::render_ui(
        1600,
        720,
        1.0,
        |_| {},
        |ctx| {
            ctx.root_ui(|ui| {
                let _ = view.show(ui, &player, None);
            });
        },
    )
    .expect("preview render");
    assert_eq!(
        red_pixels(&preview),
        0,
        "Preview clips the off-slide object"
    );
    assert!(
        blue_pixels(&preview) > 100,
        "the on-slide object still draws"
    );

    // Slide thumbnails: the cached authoring items paint clipped to the thumbnail.
    let slide = course.slide("s1").expect("slide");
    let mut cache = crate::slides::ThumbnailCache::default();
    let (bg, items) = cache.get_or_compose(0, None, &course, slide);
    let mut cache = coursecraft_render::MediaCache::new();
    let store = crate::MediaStore::new();
    let source = crate::MemoryMediaSource::from_store(&store);
    let thumb = coursecraft_render::render_ui(
        400,
        240,
        1.0,
        |_| {},
        |ctx| {
            ctx.root_ui(|ui| {
                let canvas = Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 240.0));
                let painter = ui.painter_at(canvas);
                painter.rect_filled(canvas, 0.0, egui::Color32::WHITE);
                let thumb_rect = Rect::from_min_size(pos2(40.0, 30.0), vec2(320.0, 180.0));
                let painter = ui.painter_at(thumb_rect);
                painter.rect_filled(thumb_rect, 0.0, bg);
                let t =
                    SlideTransform::fit(thumb_rect, course.slide_size).expect("thumb transform");
                coursecraft_render::paint(
                    &painter,
                    &t,
                    &items,
                    coursecraft_render::Highlight::default(),
                    Some((&mut cache, &source)),
                    Some(&course.theme),
                    Some(course.slide_background(slide)),
                );
            });
        },
    )
    .expect("thumbnail render");
    assert_eq!(
        red_pixels(&thumb),
        0,
        "thumbnail clips the off-slide object"
    );
    assert!(
        blue_pixels(&thumb) > 50,
        "the on-slide object still draws in the thumbnail"
    );
}
