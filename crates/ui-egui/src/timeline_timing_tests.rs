//! Tests for timeline Stop, the Timing dialog, and the timing and fit math (M42 steps 1 and 2).

use crate::test_harness::TestHarness;
use crate::timeline_timing::*;
use coursecraft_course::{Course, Timing};

fn hello() -> Course {
    let json = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/hello-course/course.json"
    ))
    .expect("hello course");
    Course::from_json(&json).expect("valid course")
}

fn t(start: u32, end: Option<u32>) -> Timing {
    Timing {
        start_ms: start,
        end_ms: end,
    }
}

fn items(list: &[Timing]) -> Vec<(String, Timing)> {
    list.iter()
        .enumerate()
        .map(|(i, timing)| (format!("o{i}"), *timing))
        .collect()
}

fn harness() -> TestHarness {
    let mut h = TestHarness::new(hello());
    h.editor
        .set_timeline_playback(crate::timeline_playback::TimelinePlayback::with_backend(
            Box::new(Box::new(coursecraft_playback::NullBackend::new())
                as Box<dyn coursecraft_playback::MediaBackend>),
        ));
    h.editor.selection.slide = "s-intro".into();
    h.editor.ui.bottom_tab = crate::BottomTab::Timeline;
    h.idle_frame();
    h.idle_frame();
    h
}

fn timing_of(h: &TestHarness, id: &str) -> Timing {
    h.editor
        .session
        .course
        .slide("s-intro")
        .and_then(|s| s.object(id))
        .map(|(o, _)| o.timing)
        .expect("object")
}

fn bullet_harness(count: usize, grouped: bool, layer: bool, peers: usize) -> TestHarness {
    use serde_json::json;
    let text = (1..=count)
        .map(|n| format!("Paragraph {n}"))
        .collect::<Vec<_>>()
        .join("\n\n");
    let mut objects: Vec<_> = (0..peers)
        .map(|n| {
            json!({
                "id": format!("peer{n}"), "name": format!("Peer {n}"),
                "kind": {"type": "shape", "shape": "rectangle", "fill": "#222222"},
                "frame": {"x": 240, "y": 20, "w": 50, "h": 50},
                "group": (grouped && n == 0).then_some("g")
            })
        })
        .collect();
    let bullet = json!({
        "id": "bullets", "name": "Bullet list",
        "kind": {"type": "text", "text": text},
        "frame": {"x": 20, "y": 20, "w": 200, "h": 100},
        "timing": {"start_ms": 500, "end_ms": 4500},
        "entrance": {"effect": {"type": "fade"}, "sequence": "by_paragraph", "duration_ms": 1800},
        "group": grouped.then_some("g")
    });
    let layers = if layer {
        vec![json!({"id": "layer", "name": "Layer", "duration_ms": 5000, "objects": [bullet]})]
    } else {
        objects.push(bullet);
        Vec::new()
    };
    let course = serde_json::from_value(json!({
        "schema_version": 1, "id": "test", "title": "Test",
        "slide_size": {"w": 1280, "h": 720},
        "scenes": [{"id": "scene", "title": "Scene", "slides": [{
            "id": "slide", "title": "Slide", "duration_ms": 5000,
            "objects": objects, "layers": layers,
            "cue_points": [{"id": "later", "name": "Later", "at_ms": 2300},
                {"id": "early", "name": "Before", "at_ms": 300},
                {"id": "cue", "name": "Cue", "at_ms": 1125}]
        }]}]
    }))
    .expect("bullet course");
    let mut h = TestHarness::new(course);
    h.editor.selection.slide = "slide".into();
    if layer {
        h.editor.selection.layer = Some("layer".into());
    }
    h.editor.ui.bottom_tab = crate::BottomTab::Timeline;
    h.idle_frame();
    h.idle_frame();
    h
}

fn bullet_object(h: &TestHarness) -> &coursecraft_course::Object {
    h.editor
        .session
        .course
        .slide("slide")
        .unwrap()
        .object("bullets")
        .unwrap()
        .0
}

fn starts(h: &TestHarness) -> Option<&[u32]> {
    bullet_object(h)
        .entrance
        .as_ref()
        .unwrap()
        .custom_paragraph_starts()
}

#[test]
fn m100_50_animate_inspector_paragraph_starts_typing_one_char_per_frame() {
    use egui::{Key, Modifiers};

    let mut h = bullet_harness(3, false, false, 0);
    h.editor
        .run(
            "object.set_animation",
            serde_json::json!({
                "slide": "slide", "object": "bullets", "which": "entrance",
                "animation": {"effect": {"type": "fade"}, "sequence": "by_paragraph",
                    "duration_ms": 4500}
            }),
        )
        .unwrap();
    h.editor.selection.set_many(["bullets"]);
    h.editor.ui.properties_tab = crate::PropertiesTab::Animations;
    h.idle_frame();
    h.idle_frame();
    let field = h
        .last_widgets
        .iter()
        .find(|node| node.label.as_deref() == Some("Paragraph 2 start time (seconds)"))
        .expect("accessible start time field")
        .bounds;
    let history = h.editor.session.undo_len();
    h.click_at(field.center());
    h.press(Key::A, Modifiers::COMMAND);
    for ch in ["2", ".", "5"] {
        h.type_text(ch);
        assert_eq!(starts(&h), None);
        assert_eq!(h.editor.session.undo_len(), history);
    }
    h.press(Key::Enter, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(starts(&h), Some([0, 2500, 3000].as_slice()));
    assert_eq!(h.editor.session.undo_len(), history + 1);
    let reset = h.find_text("Reset to even spacing").unwrap();
    h.click_at(reset);
    h.idle_frame();
    assert_eq!(starts(&h), None);
    assert_eq!(h.editor.session.undo_len(), history + 2);
    h.drag_by(field.center(), egui::vec2(40.0, 0.0), 8, Modifiers::NONE);
    h.idle_frame();
    let dragged = starts(&h).expect("drag creates custom timing");
    assert_eq!((dragged[0], dragged[2]), (0, 3000));
    assert!((1501..=3000).contains(&dragged[1]));
    assert_eq!(h.editor.session.undo_len(), history + 3);
}

#[test]
fn m100_50_animate_inspector_hides_paragraph_starts_for_non_text_and_blank_text() {
    use egui::{Key, Modifiers};
    use serde_json::json;

    let entrance =
        json!({"effect": {"type": "fade"}, "sequence": "by_paragraph", "duration_ms": 3000});
    let course = serde_json::from_value(json!({
        "schema_version": 1, "id": "test", "title": "Test",
        "slide_size": {"w": 1280, "h": 720},
        "scenes": [{"id": "scene", "title": "Scene", "slides": [{
            "id": "slide", "title": "Slide", "duration_ms": 5000,
            "objects": [
                {
                    "id": "img", "name": "Photo",
                    "kind": {"type": "image", "src": "photo.png"},
                    "frame": {"x": 20, "y": 20, "w": 120, "h": 80},
                    "entrance": entrance
                },
                {
                    "id": "bare_shape", "name": "Box",
                    "kind": {"type": "shape", "shape": "rectangle", "fill": "#222222"},
                    "frame": {"x": 160, "y": 20, "w": 120, "h": 80},
                    "entrance": entrance
                },
                {
                    "id": "blank_text", "name": "Empty",
                    "kind": {"type": "text", "text": ""},
                    "frame": {"x": 300, "y": 20, "w": 120, "h": 80},
                    "entrance": entrance
                },
                {
                    "id": "shape_text", "name": "Callout",
                    "kind": {
                        "type": "shape", "shape": "rectangle", "fill": "#222222",
                        "text": {"text": "Alpha\n\nBeta"}
                    },
                    "frame": {"x": 440, "y": 20, "w": 200, "h": 100},
                    "entrance": entrance
                }
            ]
        }]}]
    }))
    .expect("course");

    let mut h = TestHarness::new(course);
    h.editor.selection.slide = "slide".into();
    h.editor.ui.properties_tab = crate::PropertiesTab::Animations;
    h.idle_frame();

    for id in ["img", "bare_shape", "blank_text"] {
        h.editor.selection.set_many([id]);
        h.idle_frame();
        h.idle_frame();
        assert!(
            h.find_text("Paragraph start times").is_none(),
            "{id} should hide Paragraph start times in Animate inspector"
        );
        assert!(
            h.find_text("Reset to even spacing").is_none(),
            "{id} should hide Reset to even spacing in Animate inspector"
        );

        crate::panels::open_at(&mut h.editor, crate::dock::Panel::Animation, None);
        h.idle_frame();
        h.idle_frame();
        assert!(
            h.find_text("Paragraph start times").is_none(),
            "{id} should hide Paragraph start times in Animation panel"
        );
        assert!(
            h.find_text("Reset to even spacing").is_none(),
            "{id} should hide Reset to even spacing in Animation panel"
        );
        crate::panels::close(&mut h.editor, crate::dock::Panel::Animation);
        h.idle_frame();
    }

    h.editor.selection.set_many(["shape_text"]);
    h.idle_frame();
    h.idle_frame();
    assert!(h.find_text("Paragraph start times").is_some());
    assert!(h.find_text("Alpha").is_some());
    assert!(h.find_text("Beta").is_some());
    let field = h
        .last_widgets
        .iter()
        .find(|node| node.label.as_deref() == Some("Paragraph 2 start time (seconds)"))
        .expect("shape text paragraph 2 field")
        .bounds;
    h.click_at(field.center());
    h.press(Key::A, Modifiers::COMMAND);
    h.type_text("2.0");
    h.press(Key::Enter, Modifiers::NONE);
    h.idle_frame();
    let shape_starts = h
        .editor
        .session
        .course
        .slide("slide")
        .unwrap()
        .object("shape_text")
        .unwrap()
        .0
        .entrance
        .as_ref()
        .unwrap()
        .custom_paragraph_starts();
    assert_eq!(shape_starts, Some([0, 2000].as_slice()));

    // A blank text box carrying stale custom starts still offers Reset and then hides.
    h.editor
        .run(
            "object.set_paragraph_starts",
            json!({"slide": "slide", "object": "blank_text", "starts_ms": [1000]}),
        )
        .unwrap();
    h.editor.selection.set_many(["blank_text"]);
    h.idle_frame();
    h.idle_frame();
    assert!(h.find_text("Paragraph start times").is_some());
    let reset = h.find_text("Reset to even spacing").expect("reset button");
    h.click_at(reset);
    h.idle_frame();
    h.idle_frame();
    assert!(
        h.editor
            .session
            .course
            .slide("slide")
            .unwrap()
            .object("blank_text")
            .unwrap()
            .0
            .entrance
            .as_ref()
            .unwrap()
            .paragraph_starts_ms
            .is_none()
    );
    assert!(h.find_text("Paragraph start times").is_none());
}

fn expand_bullets(h: &mut TestHarness) {
    let toggle = h.editor.ui.timeline.bullet_toggle_rects["bullets"];
    h.click_at(toggle.center());
    h.idle_frame();
}

fn bullet_bar(h: &TestHarness, index: usize) -> egui::Rect {
    h.editor.ui.timeline.bullet_bar_rects[&("bullets".into(), index)]
}

#[test]
fn m100_50_timeline_expand_ticks_and_subrows() {
    let mut h = bullet_harness(3, true, false, 2);
    assert_eq!(
        h.editor.ui.timeline.bullet_ticks["bullets"],
        [500, 1100, 1700]
    );
    assert!(h.editor.ui.timeline.bullet_row_rects.is_empty());
    expand_bullets(&mut h);
    let tl = &h.editor.ui.timeline;
    assert_eq!(tl.bullet_bar_rects.len(), 3);
    assert_eq!(
        tl.bullet_row_rects[&("bullets".into(), 0)].top(),
        tl.object_row_rects["bullets"].bottom()
    );
    assert!(h.find_text("Paragraph 2").is_some());
    h.click_at(bullet_bar(&h, 1).center());
    assert!(h.editor.selection.contains("bullets"));
    let toggle = h.editor.ui.timeline.group_toggle_rects["g"];
    h.click_at(toggle.center());
    h.idle_frame();
    assert!(h.editor.ui.timeline.bullet_bar_rects.is_empty());
    h.click_at(toggle.center());
    h.idle_frame();
    assert_eq!(h.editor.ui.timeline.bullet_bar_rects.len(), 3);

    let mut h = bullet_harness(3, false, false, 1);
    expand_bullets(&mut h);
    let tl = &h.editor.ui.timeline;
    let start = tl.object_row_rects["peer0"].left_center() + egui::vec2(50.0, 0.0);
    let end = tl.bullet_row_rects[&("bullets".into(), 0)].left_center() + egui::vec2(50.0, 0.0);
    h.drag_by(start, end - start, 5, egui::Modifiers::NONE);
    h.idle_frame();
    let rects = &h.editor.ui.timeline.object_row_rects;
    assert!(rects["peer0"].top() < rects["bullets"].top());
    assert_eq!(
        rects["bullets"].bottom(),
        h.editor.ui.timeline.bullet_row_rects[&("bullets".into(), 0)].top()
    );

    let mut h = bullet_harness(3, false, true, 1);
    expand_bullets(&mut h);
    let tl = &h.editor.ui.timeline;
    let last = tl.bullet_row_rects[&("bullets".into(), 2)];
    assert!(
        tl.base_hide_toggle_rects["peer0"].top()
            >= last.bottom() + crate::timeline::OBJECT_ROW_HEIGHT
    );
}

#[test]
fn m100_50_timeline_drag_snap_clamp_first_drag_freeze_and_undo() {
    let mut h = bullet_harness(3, false, false, 0);
    expand_bullets(&mut h);
    let px_per_ms = h.editor.ui.timeline.object_bar_rects["bullets"].width() / 4000.0;
    let drag = |h: &mut TestHarness, ms: f32, modifiers| {
        h.drag_by(
            bullet_bar(h, 1).center(),
            egui::vec2(ms * px_per_ms, 0.0),
            5,
            modifiers,
        );
        h.idle_frame();
    };
    let undo = h.editor.undo_len_for_test();
    drag(&mut h, 50.0, egui::Modifiers::NONE);
    assert_eq!(starts(&h), Some([0, 625, 1200].as_slice()));
    assert_eq!(h.editor.undo_len_for_test(), undo + 1);
    assert!(
        h.ctx.memory(|m| m.focused().is_none()),
        "dragging a bullet bar must not trap egui keyboard focus"
    );
    h.press(egui::Key::Z, egui::Modifiers::COMMAND);
    h.idle_frame();
    assert_eq!(starts(&h), None);
    h.editor.ui.timeline.playhead_ms = 1395;
    drag(&mut h, 310.0, egui::Modifiers::NONE);
    assert_eq!(starts(&h), Some([0, 895, 1200].as_slice()));
    drag(&mut h, -255.0, egui::Modifiers::SHIFT);
    assert_eq!(starts(&h), Some([0, 645, 1200].as_slice()));
    drag(&mut h, 1100.0, egui::Modifiers::SHIFT);
    assert_eq!(starts(&h), Some([0, 1200, 1200].as_slice()));

    let start = bullet_bar(&h, 1).center();
    let end = start - egui::vec2(500.0 * px_per_ms, 0.0);
    let obj_bar = h.editor.ui.timeline.object_bar_rects["bullets"].center();
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    h.frame(vec![egui::Event::PointerMoved(start)]);
    h.frame(vec![button(start, true)]);
    h.frame(vec![egui::Event::PointerMoved(end)]);
    h.idle_frame();
    assert!(h.editor.ui.timeline.bullet_drag.is_some());
    assert_eq!(starts(&h), Some([0, 1200, 1200].as_slice()));
    let zoom_before = h.editor.ui.timeline.zoom;
    let scroll_before = h.editor.ui.timeline.scroll_x;
    h.frame(vec![
        egui::Event::PointerMoved(obj_bar),
        egui::Event::Zoom(2.0),
        egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(-80.0, 0.0),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
            source: egui::MouseWheelSource::Wheel,
        },
    ]);
    assert!(h.editor.ui.timeline.bullet_drag.is_some());
    assert!(h.editor.ui.timeline.active_drag.is_none());
    assert!(h.editor.ui.timeline.active_row_drag.is_none());
    assert_eq!(h.editor.ui.timeline.zoom, zoom_before);
    assert_eq!(h.editor.ui.timeline.scroll_x, scroll_before);
    let undo_before_cancel = h.editor.undo_len_for_test();
    h.press(egui::Key::Escape, egui::Modifiers::NONE);
    h.frame(vec![button(end, false)]);
    assert_eq!(starts(&h), Some([0, 1200, 1200].as_slice()));
    assert_eq!(h.editor.undo_len_for_test(), undo_before_cancel);
}

#[test]
fn m100_50_timeline_arrow_nudge_does_not_move_canvas_object() {
    let mut h = bullet_harness(3, false, false, 0);
    expand_bullets(&mut h);
    let frame = bullet_object(&h).frame;
    h.click_at(bullet_bar(&h, 1).center());
    h.press(egui::Key::ArrowRight, egui::Modifiers::NONE);
    assert_eq!(starts(&h), Some([0, 700, 1200].as_slice()));
    h.press(egui::Key::ArrowLeft, egui::Modifiers::SHIFT);
    assert_eq!(starts(&h), Some([0, 690, 1200].as_slice()));
    assert_eq!(bullet_object(&h).frame, frame);
    h.press(egui::Key::C, egui::Modifiers::NONE);
    assert_eq!(
        h.editor
            .session
            .course
            .slide("slide")
            .unwrap()
            .cue_points
            .len(),
        4
    );
}

#[test]
fn m100_50_timeline_bullet_focus_preserves_undo_play_cue_and_canvas_nudge() {
    let mut h = bullet_harness(3, false, false, 0);
    h.editor
        .set_timeline_playback(crate::timeline_playback::TimelinePlayback::with_backend(
            Box::new(Box::new(coursecraft_playback::NullBackend::new())
                as Box<dyn coursecraft_playback::MediaBackend>),
        ));
    expand_bullets(&mut h);
    let frame = bullet_object(&h).frame;

    // Clicking a bullet bar selects it for arrow nudging without trapping egui focus.
    h.click_at(bullet_bar(&h, 1).center());
    h.idle_frame();
    assert!(h.ctx.memory(|m| m.focused().is_none()));
    assert_eq!(
        h.editor.ui.timeline.focused_bullet,
        Some(("bullets".into(), 1))
    );

    h.press(egui::Key::ArrowRight, egui::Modifiers::NONE);
    assert_eq!(starts(&h), Some([0, 700, 1200].as_slice()));
    assert_eq!(bullet_object(&h).frame, frame);

    // Space still toggles timeline playback on and off.
    h.press(egui::Key::Space, egui::Modifiers::NONE);
    h.idle_frame();
    assert!(h.editor.timeline_playback.is_playing());
    h.press(egui::Key::Space, egui::Modifiers::NONE);
    h.idle_frame();
    assert!(!h.editor.timeline_playback.is_playing());

    // C adds a cue and Cmd/Ctrl+Z undoes the cue and then the bullet nudge.
    h.press(egui::Key::C, egui::Modifiers::NONE);
    assert_eq!(
        h.editor
            .session
            .course
            .slide("slide")
            .unwrap()
            .cue_points
            .len(),
        4
    );
    h.press(egui::Key::Z, egui::Modifiers::COMMAND);
    assert_eq!(
        h.editor
            .session
            .course
            .slide("slide")
            .unwrap()
            .cue_points
            .len(),
        3
    );
    h.press(egui::Key::Z, egui::Modifiers::COMMAND);
    assert_eq!(starts(&h), None);

    // Clicking the object row returns horizontal arrows to canvas object nudging.
    let obj_row = h.editor.ui.timeline.object_row_rects["bullets"];
    h.click_at(obj_row.left_center() + egui::vec2(55.0, 0.0));
    h.idle_frame();
    assert!(h.editor.ui.timeline.focused_bullet.is_none());
    h.press(egui::Key::ArrowRight, egui::Modifiers::NONE);
    assert_eq!(starts(&h), None);
    assert!(bullet_object(&h).frame.x > frame.x);

    // Collapsing a parent group also clears focused_bullet so hidden bullets do not intercept keys.
    let mut grouped = bullet_harness(3, true, false, 1);
    expand_bullets(&mut grouped);
    let grouped_frame = bullet_object(&grouped).frame;
    grouped.click_at(bullet_bar(&grouped, 1).center());
    assert_eq!(
        grouped.editor.ui.timeline.focused_bullet,
        Some(("bullets".into(), 1))
    );
    let group_toggle = grouped.editor.ui.timeline.group_toggle_rects["g"];
    grouped.click_at(group_toggle.center());
    grouped.idle_frame();
    assert!(grouped.editor.ui.timeline.focused_bullet.is_none());
    grouped.press(egui::Key::ArrowRight, egui::Modifiers::NONE);
    assert_eq!(starts(&grouped), None);
    assert!(bullet_object(&grouped).frame.x > grouped_frame.x);

    // Keyboard Tab focus on a bullet bar still nudges with ArrowRight and opens the Shift+F10 menu.
    let mut tab_h = bullet_harness(3, false, false, 0);
    expand_bullets(&mut tab_h);
    let tab_frame = bullet_object(&tab_h).frame;
    let mut reached_tab_focus = false;
    for _ in 0..200 {
        tab_h.press(egui::Key::Tab, egui::Modifiers::NONE);
        if tab_h.ctx.memory(|m| m.focused().is_some())
            && tab_h.editor.ui.timeline.focused_bullet == Some(("bullets".into(), 0))
        {
            reached_tab_focus = true;
            break;
        }
    }
    assert!(reached_tab_focus, "Tab should focus the first bullet bar");
    tab_h.press(egui::Key::ArrowRight, egui::Modifiers::NONE);
    assert_eq!(starts(&tab_h), Some([100, 600, 1200].as_slice()));
    assert_eq!(bullet_object(&tab_h).frame, tab_frame);
    tab_h.press(egui::Key::F10, egui::Modifiers::SHIFT);
    assert!(tab_h.find_text("Set to playhead").is_some());
    assert!(tab_h.find_text("Reset to even spacing").is_some());
}

#[test]
fn m100_50_timeline_menus_set_playhead_align_cue_reset_and_align_bullets_to_cues() {
    let mut h = bullet_harness(3, false, false, 0);
    expand_bullets(&mut h);
    let click_menu = |h: &mut TestHarness, label| {
        let click = h.find_text(label).expect(label);
        h.click_at(click);
        h.idle_frame();
    };
    h.editor.ui.timeline.playhead_ms = 1350;
    h.right_click_at(bullet_bar(&h, 1).center());
    click_menu(&mut h, "Set to playhead");
    assert_eq!(starts(&h), Some([0, 850, 1200].as_slice()));
    h.right_click_at(bullet_bar(&h, 1).center());
    let submenu = h.find_text("Align to cue").unwrap();
    h.click_at(submenu);
    click_menu(&mut h, "Cue (0:01.1)");
    assert_eq!(starts(&h), Some([0, 625, 1200].as_slice()));
    h.click_at(bullet_bar(&h, 1).center());
    h.press(egui::Key::F10, egui::Modifiers::SHIFT);
    click_menu(&mut h, "Reset to even spacing");
    assert_eq!(starts(&h), None);
    let row = h.editor.ui.timeline.object_row_rects["bullets"];
    h.right_click_at(row.left_center() + egui::vec2(55.0, 0.0));
    click_menu(&mut h, "Align bullets to cues");
    assert_eq!(starts(&h), Some([625, 1800, 3600].as_slice()));
}

#[test]
fn m100_50_timeline_many_objects_and_200_paragraphs_fast() {
    let mut h = bullet_harness(200, false, false, 49);
    expand_bullets(&mut h);
    assert_eq!(h.editor.ui.timeline.cached_objects.len(), 50);
    assert_eq!(
        h.editor.ui.timeline.cached_objects[49]
            .bullet_previews
            .len(),
        200
    );
    let started = std::time::Instant::now();
    for _ in 0..12 {
        h.idle_frame();
        assert!((1..20).contains(&h.editor.ui.timeline.bullet_row_rects.len()));
    }
    assert!(
        started.elapsed() < std::time::Duration::from_secs(3),
        "{:?} for 12 frames",
        started.elapsed()
    );
    let pos = bullet_bar(&h, 1).center();
    h.scroll_over(pos, -600.0);
    h.idle_frame();
    assert!(
        !h.editor
            .ui
            .timeline
            .bullet_row_rects
            .contains_key(&("bullets".into(), 0))
    );
    assert!(!h.editor.ui.timeline.bullet_row_rects.is_empty());
}

#[test]
fn stop_returns_the_playhead_to_where_play_started() {
    let mut h = harness();
    h.editor.ui.timeline.playhead_ms = 1500;
    let play = h.editor.ui.timeline.play_button_rect.expect("play");
    h.click_at(play.center());
    h.idle_frame();
    assert!(h.editor.timeline_playback.is_playing());
    assert_eq!(h.editor.ui.timeline.play_origin_ms, 1500);
    h.editor.ui.timeline.playhead_ms = 3000;
    let stop = h.editor.ui.timeline.stop_button_rect.expect("stop");
    h.click_at(stop.center());
    h.idle_frame();
    assert!(!h.editor.timeline_playback.is_playing());
    assert_eq!(h.editor.ui.timeline.playhead_ms, 1500);
}

#[test]
fn stop_after_pause_goes_back_and_is_then_disabled() {
    let mut h = harness();
    assert_eq!(h.editor.ui.timeline.playhead_ms, 0);
    let play = h.editor.ui.timeline.play_button_rect.expect("play");
    h.click_at(play.center());
    h.idle_frame();
    h.click_at(play.center());
    h.editor.ui.timeline.playhead_ms = 2000;
    h.idle_frame();
    assert!(!h.editor.timeline_playback.is_playing());
    h.editor.stop_timeline_playback(4000);
    assert_eq!(h.editor.ui.timeline.playhead_ms, 0);
    // Nothing plays and the playhead is at the start: Stop does nothing.
    let stop = h.editor.ui.timeline.stop_button_rect.expect("stop");
    h.editor.ui.timeline.playhead_ms = 0;
    h.click_at(stop.center());
    assert_eq!(h.editor.ui.timeline.playhead_ms, 0);
}

#[test]
fn stop_writes_no_undo_entries() {
    let mut h = harness();
    let before = h.editor.undo_len_for_test();
    h.editor.toggle_timeline_playback(4000);
    h.editor.stop_timeline_playback(4000);
    assert_eq!(h.editor.undo_len_for_test(), before);
}

#[test]
fn mixed_selection_shows_empty_fields() {
    let (start, duration, mode) = common_fields(&[t(1000, Some(3000)), t(1000, Some(3000))]);
    assert_eq!(start, Some(1000));
    assert_eq!(duration, Some(2000));
    assert_eq!(mode, Some(EndMode::Custom));
    let (start, duration, mode) = common_fields(&[t(1000, Some(3000)), t(0, None)]);
    assert_eq!((start, duration, mode), (None, None, None));
}

#[test]
fn timing_math_clamps_to_the_slide() {
    let list = items(&[t(0, Some(1000))]);
    let edit = TimingEdit {
        start_ms: Some(3900),
        duration_ms: Some(5000),
        mode: None,
    };
    let plan = plan_timing(&list, 4000, edit, false);
    assert_eq!(plan.owner_ms, None);
    // Start stays 100 ms inside the slide; the end stops at the slide's end.
    assert_eq!(plan.changes[0].1, t(3900, Some(4000)));
    let plan = plan_timing(&list, 4000, edit, true);
    assert_eq!(plan.changes[0].1, t(3900, Some(8900)));
    assert_eq!(plan.owner_ms, Some(8900));
}

#[test]
fn timing_math_survives_hostile_values() {
    let list = items(&[t(u32::MAX, Some(u32::MAX)), t(5, Some(5))]);
    let edit = TimingEdit {
        start_ms: Some(u32::MAX),
        duration_ms: Some(u32::MAX),
        mode: Some(EndMode::Custom),
    };
    for extend in [false, true] {
        let plan = plan_timing(&list, 0, edit, extend);
        for (_, timing) in &plan.changes {
            assert!(timing.start_ms < timing.end_ms.expect("end"));
            assert!(timing.end_ms.expect("end") <= coursecraft_course::MAX_TIMELINE_DURATION_MS);
        }
    }
    let plan = plan_align(&list, 0, u32::MAX, true);
    assert!(
        plan.owner_ms
            .is_none_or(|ms| ms <= coursecraft_course::MAX_TIMELINE_DURATION_MS)
    );
}

#[test]
fn modes_set_show_until_end_and_always() {
    let list = items(&[t(500, Some(900)), t(0, None)]);
    let until = plan_timing(
        &list,
        4000,
        TimingEdit {
            mode: Some(EndMode::UntilEnd),
            ..TimingEdit::default()
        },
        false,
    );
    assert_eq!(until.changes, vec![("o0".to_owned(), t(500, None))]);
    let always = plan_timing(
        &list,
        4000,
        TimingEdit {
            mode: Some(EndMode::Always),
            ..TimingEdit::default()
        },
        false,
    );
    assert_eq!(always.changes, vec![("o0".to_owned(), t(0, None))]);
}

#[test]
fn align_keeps_length_and_cuts_at_the_end() {
    let list = items(&[t(0, Some(1000)), t(200, None)]);
    let plan = plan_align(&list, 4000, 3500, false);
    assert_eq!(plan.changes[0].1, t(3500, Some(4000)));
    assert_eq!(plan.changes[1].1, t(3500, None));
    let plan = plan_align(&list, 4000, 3500, true);
    assert_eq!(plan.changes[0].1, t(3500, Some(4500)));
    assert_eq!(plan.owner_ms, Some(4500));
    // A cue point past the end is cut to the slide.
    let plan = plan_align(&list, 4000, 9000, false);
    assert_eq!(plan.changes[0].1, t(3900, Some(4000)));
}

#[test]
fn fit_uses_ends_media_and_the_last_cue() {
    let item = |timing, media| FitItem {
        timing,
        media_len_ms: media,
    };
    assert_eq!(fit_duration_ms(&[], 0), None);
    assert_eq!(fit_duration_ms(&[item(t(0, None), None)], 9000), None);
    assert_eq!(
        fit_duration_ms(
            &[
                item(t(0, Some(2500)), None),
                item(t(1000, None), Some(2000))
            ],
            0
        ),
        Some(3000)
    );
    assert_eq!(
        fit_duration_ms(&[item(t(0, Some(2500)), None)], 4000),
        Some(4000)
    );
    assert_eq!(
        fit_duration_ms(&[item(t(0, None), Some(u32::MAX))], 0),
        Some(coursecraft_course::MAX_TIMELINE_DURATION_MS)
    );
}

#[test]
fn seconds_fields_parse_and_format() {
    assert_eq!(parse_seconds_field(""), Ok(None));
    assert_eq!(parse_seconds_field(" 1,5 "), Ok(Some(1500)));
    assert_eq!(parse_seconds_field("-3"), Ok(Some(0)));
    assert_eq!(parse_seconds_field("abc"), Err(NotANumber));
    assert_eq!(parse_seconds_field("NaN"), Err(NotANumber));
    assert_eq!(
        parse_seconds_field("1e12"),
        Ok(Some(coursecraft_course::MAX_TIMELINE_DURATION_MS))
    );
    assert_eq!(format_seconds_field(1234), "1.234");
    assert_eq!(format_seconds_field(2000), "2");
}

#[test]
fn timing_dialog_applies_to_every_selected_object_as_one_undo_step() {
    let mut h = harness();
    h.editor.selection.set_many(["title", "btn-start"]);
    let before = h.editor.undo_len_for_test();
    open_timing_dialog(&mut h.editor);
    let dialog = h.editor.ui.timeline.timing_dialog.clone().expect("open");
    assert_eq!(dialog.objects.len(), 2);
    assert_eq!(dialog.start, "", "mixed starts show empty");
    {
        let d = h.editor.ui.timeline.timing_dialog.as_mut().expect("open");
        d.start = "2".into();
        d.duration = "5".into();
        d.extend = true;
    }
    assert!(apply_timing_dialog(&mut h.editor));
    assert_eq!(timing_of(&h, "title"), t(2000, Some(7000)));
    assert_eq!(timing_of(&h, "btn-start"), t(2000, Some(7000)));
    let slide = h.editor.session.course.slide("s-intro").expect("slide");
    assert_eq!(slide.duration_ms, 7000, "slide extended");
    assert_eq!(h.editor.undo_len_for_test(), before + 1);
    h.editor.run("edit.undo", serde_json::json!({}));
    assert_eq!(timing_of(&h, "title"), t(0, None));
    let slide = h.editor.session.course.slide("s-intro").expect("slide");
    assert_eq!(slide.duration_ms, 4000);
}

#[test]
fn timing_dialog_does_not_apply_a_field_that_is_not_a_number() {
    let mut h = harness();
    h.editor.selection.set_many(["title"]);
    open_timing_dialog(&mut h.editor);
    h.editor
        .ui
        .timeline
        .timing_dialog
        .as_mut()
        .expect("open")
        .start = "soon".into();
    assert!(!apply_timing_dialog(&mut h.editor));
    assert!(h.editor.ui.timeline.timing_dialog.is_some());
}

#[test]
fn fit_to_longest_sets_the_slide_duration_in_one_undo_step() {
    let mut h = harness();
    h.editor.run(
        "object.update",
        serde_json::json!({"slide": "s-intro", "object": "title",
            "timing": {"start_ms": 0, "end_ms": 2500}}),
    );
    h.editor.run(
        "object.update",
        serde_json::json!({"slide": "s-intro", "object": "btn-start",
            "timing": {"start_ms": 1000, "end_ms": 3200}}),
    );
    let before = h.editor.undo_len_for_test();
    assert_eq!(fit_target_ms(&h.editor), Some(3200));
    fit_to_longest(&mut h.editor);
    let slide = h.editor.session.course.slide("s-intro").expect("slide");
    assert_eq!(slide.duration_ms, 3200);
    assert_eq!(h.editor.undo_len_for_test(), before + 1);
}

#[test]
fn row_menu_aligns_to_the_playhead_and_to_a_cue_point() {
    let mut h = harness();
    h.editor.run(
        "slide.add_cue",
        serde_json::json!({"slide": "s-intro", "at_ms": 2400, "name": "Mid"}),
    );
    h.editor.selection.set_many(["btn-start"]);
    h.editor.ui.timeline.playhead_ms = 1800;
    let at = h.editor.ui.timeline.playhead_ms;
    align_selection(&mut h.editor, at);
    assert_eq!(timing_of(&h, "btn-start"), t(1800, None));
    let cue = crate::timeline_menu::owner_cues(&h.editor);
    assert_eq!(cue.len(), 1);
    align_selection(&mut h.editor, cue[0].2);
    assert_eq!(timing_of(&h, "btn-start"), t(2400, None));
    set_mode(&mut h.editor, EndMode::Always);
    assert_eq!(timing_of(&h, "btn-start"), t(0, None));
}

#[test]
fn right_click_menu_lists_the_timing_entries() {
    let mut h = harness();
    h.editor.selection.set_many(["btn-start"]);
    h.idle_frame();
    let row = h
        .editor
        .ui
        .timeline
        .object_row_rects
        .get("btn-start")
        .copied()
        .expect("row");
    h.right_click_at(row.center());
    h.idle_frame();
    for label in [
        "Timing…",
        "Align to Playhead",
        "Align to Cue Point",
        "Reset Timing",
        "Show Until End",
        "Show Always",
        "Cut",
        "Duplicate",
        "Delete",
    ] {
        assert!(h.find_text(label).is_some(), "menu lists {label}");
    }
    let timing = h.find_text("Timing…").expect("timing entry");
    h.click_at(timing);
    h.idle_frame();
    assert!(h.editor.ui.timeline.timing_dialog.is_some());
}

#[test]
fn empty_track_menu_adds_and_clears_cue_points_with_a_confirm() {
    let mut h = harness();
    h.idle_frame();
    let empty = h.editor.ui.timeline.empty_track_rect.expect("empty area");
    h.editor.ui.timeline.playhead_ms = 1000;
    h.right_click_at(empty.center());
    h.idle_frame();
    for label in [
        "Fit to Longest",
        "Add Cue Point at Playhead",
        "Remove All Cue Points",
    ] {
        assert!(h.find_text(label).is_some(), "menu lists {label}");
    }
    let add = h.find_text("Add Cue Point at Playhead").expect("add");
    h.click_at(add);
    h.idle_frame();
    assert_eq!(crate::timeline_menu::owner_cues(&h.editor).len(), 1);
    h.editor.run(
        "slide.add_cue",
        serde_json::json!({"slide": "s-intro", "at_ms": 2000}),
    );
    crate::timeline_menu::ask_clear_cues(&mut h.editor);
    let pending = h
        .editor
        .ui
        .timeline
        .pending_clear_cues
        .clone()
        .expect("confirm");
    assert_eq!(pending.cues, 2);
    // Nothing is removed until the author confirms.
    assert_eq!(crate::timeline_menu::owner_cues(&h.editor).len(), 2);
    let before = h.editor.undo_len_for_test();
    crate::timeline_menu::clear_cues(&mut h.editor, "s-intro", None);
    assert!(crate::timeline_menu::owner_cues(&h.editor).is_empty());
    assert_eq!(h.editor.undo_len_for_test(), before + 1, "one undo step");
}
