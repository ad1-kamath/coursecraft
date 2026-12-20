//! Media in the Properties panel (`docs/ui/panels.md`): Picture, Video and Audio
//! sections, their More… rows, and the launchers that open them.

use crate::dock::{self, Panel};
use crate::panels::{self, Section};
use crate::test_harness::TestHarness;
use coursecraft_course::Course;

/// Open Properties at `section` with every other section collapsed, so the rows
/// of the section sit at the top of the panel.
fn open_section(h: &mut TestHarness, section: Section) {
    h.collapse_sections_except(&[section]);
    panels::open_at(&mut h.editor, Panel::Properties, Some(section));
}

/// Every text painted inside `rect` this frame, with its center.
fn texts_in(h: &mut TestHarness, rect: egui::Rect) -> Vec<(String, egui::Pos2)> {
    fn walk(shape: &egui::epaint::Shape, rect: egui::Rect, out: &mut Vec<(String, egui::Pos2)>) {
        match shape {
            egui::epaint::Shape::Text(t) => {
                let center = crate::test_harness::text_center(t);
                if rect.contains(center) {
                    out.push((t.galley.text().to_owned(), center));
                }
            }
            egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| walk(s, rect, out)),
            _ => {}
        }
    }
    let shapes = h.frame_shapes(Vec::new());
    let mut out = Vec::new();
    for clipped in &shapes {
        walk(&clipped.shape, rect, &mut out);
    }
    out
}

fn frames(h: &mut TestHarness, n: usize) {
    for _ in 0..n {
        h.idle_frame();
    }
}

fn media_harness() -> TestHarness {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "panels-media",
        "title": "Media panels",
        "slide_size": { "w": 1000, "h": 600 },
        "variables": [{ "name": "aud_ended", "value": false }],
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "sl1",
                "title": "Slide 1",
                "duration_ms": 6000,
                "objects": [
                    {
                        "id": "aud1",
                        "kind": { "type": "audio", "src": "media/clip.mp3", "autoplay": true },
                        "frame": { "x": 40.0, "y": 40.0, "w": 64.0, "h": 64.0 },
                        "timing": { "start_ms": 0, "end_ms": 5000 }
                    },
                    {
                        "id": "img1",
                        "kind": { "type": "image", "src": "media/pic.png" },
                        "frame": { "x": 100.0, "y": 80.0, "w": 200.0, "h": 120.0 }
                    },
                    {
                        "id": "vid1",
                        "kind": { "type": "video", "src": "media/clip.mp4" },
                        "frame": { "x": 320.0, "y": 80.0, "w": 240.0, "h": 135.0 },
                        "timing": { "start_ms": 0, "end_ms": 6000 }
                    }
                ],
                "triggers": [{
                    "when": { "event": "media_ends", "object": "aud1" },
                    "action": {
                        "action": "set_variable",
                        "variable": "aud_ended",
                        "op": "assign",
                        "value": true
                    }
                }]
            }]
        }]
    });
    let course = Course::from_json(&json.to_string()).expect("valid course");
    let mut h = TestHarness::new_with_size(course, (1600.0, 900.0));
    h.editor.ui.dock.enabled = true;
    h.editor.ui.ribbon.visible = true;
    h.editor.selection = crate::Selection::new("sl1");
    frames(&mut h, 3);
    h
}

fn find_any_text_clipped_in(
    h: &mut TestHarness,
    in_rect: egui::Rect,
) -> Option<(String, egui::Pos2, egui::Rect)> {
    fn walk(shape: &egui::epaint::Shape, in_rect: egui::Rect) -> Option<(String, egui::Pos2)> {
        match shape {
            egui::epaint::Shape::Text(t) => {
                let center = crate::test_harness::text_center(t);
                in_rect
                    .contains(center)
                    .then(|| (t.galley.text().to_owned(), center))
            }
            egui::epaint::Shape::Vec(v) => v.iter().find_map(|s| walk(s, in_rect)),
            _ => None,
        }
    }
    let shapes = h.frame_shapes(Vec::new());
    shapes
        .iter()
        .find_map(|cs| walk(&cs.shape, in_rect).map(|(text, p)| (text, p, cs.clip_rect)))
}

fn find_text_clipped_in(
    h: &mut TestHarness,
    label: &str,
    in_rect: egui::Rect,
) -> Option<(egui::Pos2, egui::Rect)> {
    fn walk(shape: &egui::epaint::Shape, label: &str, in_rect: egui::Rect) -> Option<egui::Pos2> {
        match shape {
            egui::epaint::Shape::Text(t) if t.galley.text() == label => {
                let center = crate::test_harness::text_center(t);
                in_rect.contains(center).then_some(center)
            }
            egui::epaint::Shape::Vec(v) => v.iter().find_map(|s| walk(s, label, in_rect)),
            _ => None,
        }
    }
    let shapes = h.frame_shapes(Vec::new());
    shapes
        .iter()
        .find_map(|cs| walk(&cs.shape, label, in_rect).map(|p| (p, cs.clip_rect)))
}

fn scroll_label_into_view(h: &mut TestHarness, rect: egui::Rect, label: &str) {
    for dy in std::iter::repeat_n(-40.0, 40).chain(std::iter::repeat_n(40.0, 80)) {
        if h.find_text_in(label, rect.shrink2(egui::vec2(0.0, 24.0)))
            .is_some()
        {
            return;
        }
        h.scroll_over(rect.center(), dy);
    }
}

#[test]
fn m101_media_panel_audio_fades_loop_and_preview_agreement() {
    let mut h = media_harness();
    h.editor.selection.object = Some("aud1".into());
    frames(&mut h, 1);

    let audio_tab = crate::ribbon::spec::CONTEXT_TABS
        .iter()
        .find(|t| t.context == crate::ribbon::spec::Context::Audio)
        .expect("audio context tab");
    let audio_opts = audio_tab
        .tab
        .groups
        .iter()
        .find(|g| g.id == "audio_options")
        .expect("audio_options group");
    assert_eq!(
        audio_opts.launcher,
        Some(crate::ribbon::spec::Action::Ui(
            crate::ribbon::spec::UiAction::PanelAt(Panel::Properties, Some(Section::ObjectAudio))
        ))
    );

    open_section(&mut h, Section::ObjectAudio);
    frames(&mut h, 3);
    let rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Properties)
        .expect("Properties drawn");

    // Edit Fade in and Fade out in the Audio section.
    let fade_in_label = h.scroll_right_panel_to("Fade in").expect("Fade in label");
    h.set_field(egui::pos2(rect.min.x + 145.0, fade_in_label.y), "2.0");
    frames(&mut h, 2);

    let fade_out_label = h.scroll_right_panel_to("Fade out").expect("Fade out label");
    h.set_field(egui::pos2(rect.min.x + 145.0, fade_out_label.y), "1.5");
    frames(&mut h, 2);

    // Toggle Loop checkbox to the right of the Loop label.
    let loop_label = h.scroll_right_panel_to("Loop").expect("Loop label");
    h.click_at(egui::pos2(rect.min.x + 138.0, loop_label.y));
    frames(&mut h, 2);

    let slide = h.editor.session.course.slide("sl1").expect("slide");
    let (fade_in_ms, fade_out_ms, loop_playback) = match &slide.object("aud1").expect("aud1").0.kind
    {
        coursecraft_course::ObjectKind::Audio {
            fade_in_ms,
            fade_out_ms,
            loop_playback,
            ..
        } => (*fade_in_ms, *fade_out_ms, *loop_playback),
        other => panic!("expected audio, got {other:?}"),
    };
    assert_eq!(fade_in_ms, 2000);
    assert_eq!(fade_out_ms, 1500);
    assert!(loop_playback);

    // Editor preview (Player + MediaDriver) applies the same fade & loop rule.
    struct DummyMediaSource;
    impl coursecraft_render::MediaSource for DummyMediaSource {
        fn get(&self, _src: &str) -> coursecraft_render::MediaFetch {
            coursecraft_render::MediaFetch::Ready(std::sync::Arc::from(b"dummy".as_slice()))
        }
    }
    #[derive(Default)]
    struct PreviewMockState {
        fade_gains: Vec<f32>,
        seeks: Vec<u64>,
        plays: usize,
        position: Option<u64>,
        ended: Vec<String>,
    }
    struct PreviewMockBackend(std::rc::Rc<std::cell::RefCell<PreviewMockState>>);
    impl coursecraft_playback::MediaBackend for PreviewMockBackend {
        fn play(
            &mut self,
            _object: &str,
            _src: &str,
            _kind: coursecraft_playback::MediaKind,
            _bytes: std::sync::Arc<[u8]>,
        ) {
            self.0.borrow_mut().plays += 1;
        }
        fn pause(&mut self, _object: &str) {}
        fn stop(&mut self, _object: &str) {}
        fn stop_all(&mut self) {}
        fn seek(&mut self, _object: &str, ms: u64) {
            let mut s = self.0.borrow_mut();
            s.seeks.push(ms);
            s.position = Some(ms);
        }
        fn set_volume(&mut self, _volume: f32) {}
        fn set_object_fade_gain(&mut self, _object: &str, gain: f32) {
            self.0.borrow_mut().fade_gains.push(gain);
        }
        fn take_ended(&mut self) -> Vec<String> {
            std::mem::take(&mut self.0.borrow_mut().ended)
        }
        fn position_ms(&self, _object: &str) -> Option<u64> {
            self.0.borrow().position
        }
        fn duration_ms(&self, _object: &str) -> Option<u64> {
            Some(5000)
        }
        fn layout_video(&mut self, _object: &str, _rect: Option<[f32; 4]>) {}
    }

    let state = std::rc::Rc::new(std::cell::RefCell::new(PreviewMockState::default()));
    let mut driver = coursecraft_render::MediaDriver::new()
        .with_backend(Box::new(PreviewMockBackend(std::rc::Rc::clone(&state))));
    let mut player = coursecraft_logic::Player::new(&h.editor.session.course).expect("player");
    let step1 = player.handle(&coursecraft_logic::Input::Start);
    let _ = driver.apply(&player, &step1, Some(&DummyMediaSource));
    assert_eq!(state.borrow().plays, 1);
    assert_eq!(state.borrow().fade_gains.first().copied(), Some(0.0));

    // At 1000 ms (half of 2000 ms fade_in_ms), fade gain is 0.5.
    state.borrow_mut().fade_gains.clear();
    state.borrow_mut().position = Some(1000);
    for input in driver.media_time_inputs(&player, 1000) {
        let effects = player.handle(&input);
        let _ = driver.apply(&player, &effects, Some(&DummyMediaSource));
    }
    assert!(
        state
            .borrow()
            .fade_gains
            .iter()
            .any(|g| (*g - 0.5).abs() < 0.05),
        "expected fade-in gain ~0.5 at 1000 ms, got: {:?}",
        state.borrow().fade_gains
    );

    // At 4250 ms (half of 1500 ms fade_out_ms on a 5000 ms clip), fade gain ramps down to ~0.5.
    state.borrow_mut().fade_gains.clear();
    state.borrow_mut().position = Some(4250);
    for input in driver.media_time_inputs(&player, 3250) {
        let effects = player.handle(&input);
        let _ = driver.apply(&player, &effects, Some(&DummyMediaSource));
    }
    assert!(
        state
            .borrow()
            .fade_gains
            .iter()
            .any(|g| (*g - 0.5).abs() < 0.05),
        "expected fade-out gain ~0.5 at 4250 ms, got: {:?}",
        state.borrow().fade_gains
    );

    // When backend reports ended, looping audio restarts at 0 without firing OnMediaEnds.
    state.borrow_mut().ended.push("aud1".into());
    for signal in driver.poll(Some(&DummyMediaSource)) {
        let input = driver.current_input(signal).expect("current audio");
        let effects = player.handle(&input);
        let _ = driver.apply(&player, &effects, Some(&DummyMediaSource));
    }
    assert!(
        !state.borrow().seeks.is_empty() || state.borrow().plays >= 2,
        "expected loop restart (seek or replay), got seeks={:?} plays={}",
        state.borrow().seeks,
        state.borrow().plays
    );
    assert_eq!(
        player.variable("aud_ended"),
        Some(&coursecraft_course::Value::Bool(false)),
        "looping audio must not fire OnMediaEnds triggers"
    );
}

#[test]
fn m91_t2_media_fade_and_crop_drag_commit_single_undo_and_type_then_enter() {
    let mut h = media_harness();

    // 1. Dragging Fade in over 5 frames commits once (one undo step) and
    //    multi-frame typing into Fade out commits cleanly on Enter.
    h.editor.selection.object = Some("aud1".into());
    frames(&mut h, 1);
    open_section(&mut h, Section::ObjectAudio);
    frames(&mut h, 3);
    let rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Properties)
        .expect("Properties drawn");

    let fade_in_label = h.scroll_right_panel_to("Fade in").expect("Fade in label");
    h.drag_value_by(egui::pos2(rect.min.x + 145.0, fade_in_label.y), 25.0, 5);
    frames(&mut h, 2);

    let read_audio_fades = |h: &TestHarness| {
        let slide = h.editor.session.course.slide("sl1").expect("slide");
        match &slide.object("aud1").expect("aud1").0.kind {
            coursecraft_course::ObjectKind::Audio {
                fade_in_ms,
                fade_out_ms,
                ..
            } => (*fade_in_ms, *fade_out_ms),
            other => panic!("expected audio, got {other:?}"),
        }
    };
    let (fade_in_after_drag, _) = read_audio_fades(&h);
    assert!(
        fade_in_after_drag > 0,
        "dragging Fade in should update fade_in_ms, got {fade_in_after_drag}"
    );
    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    assert_eq!(
        read_audio_fades(&h).0,
        0,
        "one undo must restore fade_in_ms after a multi-frame drag"
    );

    let fade_out_label = h.scroll_right_panel_to("Fade out").expect("Fade out label");
    h.type_field_then_enter(egui::pos2(rect.min.x + 145.0, fade_out_label.y), "1.5");
    frames(&mut h, 2);
    assert_eq!(
        read_audio_fades(&h).1,
        1500,
        "multi-frame typing then Enter must commit Fade out"
    );

    // 2. Dragging Crop left over 5 frames commits once (one undo step) and
    //    multi-frame typing into Crop top commits cleanly on Enter.
    h.editor.selection = crate::Selection::new("sl1");
    h.editor.selection.object = Some("img1".into());
    frames(&mut h, 1);
    open_section(&mut h, Section::ObjectPicture);
    frames(&mut h, 3);
    let rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Properties)
        .expect("Properties drawn");

    let crop_left_label = h
        .scroll_right_panel_to("Crop left")
        .expect("Crop left label");
    h.drag_value_by(egui::pos2(rect.min.x + 145.0, crop_left_label.y), 30.0, 5);
    frames(&mut h, 2);

    let read_crop = |h: &TestHarness| {
        let slide = h.editor.session.course.slide("sl1").expect("slide");
        match &slide.object("img1").expect("img1").0.kind {
            coursecraft_course::ObjectKind::Image { crop, .. } => *crop,
            other => panic!("expected image, got {other:?}"),
        }
    };
    let after_drag = read_crop(&h).expect("crop set by drag");
    assert!(
        after_drag.x > 0.0,
        "expected positive crop.x, got {after_drag:?}"
    );
    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    assert!(
        read_crop(&h).is_none(),
        "one undo must restore crop after a multi-frame drag"
    );

    let crop_top_label = h.scroll_right_panel_to("Crop top").expect("Crop top label");
    h.type_field_then_enter(egui::pos2(rect.min.x + 145.0, crop_top_label.y), "15");
    frames(&mut h, 2);
    let after_type = read_crop(&h).expect("crop set by typing");
    assert!(
        (after_type.y - 0.15).abs() < 1e-3,
        "expected crop.y ~ 0.15 after type_field_then_enter, got {after_type:?}"
    );
}

#[test]
fn m101_media_panel_picture_single_reset_crop_and_locked_guard() {
    let mut h = media_harness();
    h.editor.selection.object = Some("img1".into());
    assert!(
        h.editor
            .run(
                "object.set_crop",
                serde_json::json!({
                    "slide": "sl1",
                    "object": "img1",
                    "crop": { "x": 0.1, "y": 0.0, "w": 0.9, "h": 1.0 },
                    "frame": { "x": 120.0, "y": 80.0, "w": 180.0, "h": 120.0 }
                }),
            )
            .is_some()
    );
    frames(&mut h, 1);
    open_section(&mut h, Section::ObjectPicture);
    frames(&mut h, 3);
    let rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Properties)
        .expect("Properties drawn");

    // Only one reset button is shown ("Reset crop"); no duplicate "Reset" button.
    h.scroll_right_panel_to("Reset crop");
    let reset_crop_positions: Vec<_> = h
        .find_texts("Reset crop")
        .into_iter()
        .filter(|p| rect.contains(*p))
        .collect();
    assert_eq!(
        reset_crop_positions.len(),
        1,
        "expected exactly one Reset crop button, got {reset_crop_positions:?}"
    );
    assert!(
        h.scroll_right_panel_to("Reset").is_none(),
        "duplicate Reset button must not appear below Reset crop"
    );

    // Clicking Reset crop clears the crop and restores the original frame.
    let reset_crop = h
        .scroll_right_panel_to("Reset crop")
        .expect("Reset crop button");
    h.click_at(reset_crop);
    frames(&mut h, 2);
    let slide = h.editor.session.course.slide("sl1").expect("slide");
    let img = slide.object("img1").expect("img1").0;
    match &img.kind {
        coursecraft_course::ObjectKind::Image { crop, .. } => {
            assert!(crop.is_none(), "Reset crop must clear crop");
        }
        other => panic!("expected image, got {other:?}"),
    }
    assert!(
        (img.frame.x - 100.0).abs() < 0.5,
        "frame.x = {}",
        img.frame.x
    );
    assert!(
        (img.frame.w - 200.0).abs() < 0.5,
        "frame.w = {}",
        img.frame.w
    );

    // Locking the picture disables Scale width/height and numeric crop so edits cannot mutate frame/crop.
    assert!(
        h.editor
            .run(
                "object.lock",
                serde_json::json!({ "slide": "sl1", "object": "img1", "locked": true }),
            )
            .is_some()
    );
    assert!(
        h.editor
            .session
            .course
            .slide("sl1")
            .expect("slide")
            .object("img1")
            .expect("img1")
            .0
            .locked
    );
    frames(&mut h, 2);
    let scale_w_label = h
        .scroll_right_panel_to("Scale width")
        .expect("Scale width label");
    let crop_left_label = h
        .scroll_right_panel_to("Crop left")
        .expect("Crop left label");
    let scale_w_pos = egui::pos2(rect.min.x + 145.0, scale_w_label.y);
    let crop_left_pos = egui::pos2(rect.min.x + 145.0, crop_left_label.y);
    assert!(
        h.last_widgets
            .iter()
            .any(|w| w.bounds.contains(scale_w_pos) && w.disabled),
        "Scale width control must be disabled when picture is locked"
    );
    assert!(
        h.last_widgets
            .iter()
            .any(|w| w.bounds.contains(crop_left_pos) && w.disabled),
        "Crop left control must be disabled when picture is locked"
    );
    h.set_field(scale_w_pos, "200");
    h.set_field(crop_left_pos, "20");
    frames(&mut h, 2);

    let slide = h.editor.session.course.slide("sl1").expect("slide");
    let img = slide.object("img1").expect("img1").0;
    assert!(
        (img.frame.w - 200.0).abs() < 0.5,
        "locked picture frame changed"
    );
    match &img.kind {
        coursecraft_course::ObjectKind::Image { crop, .. } => {
            assert!(crop.is_none(), "locked picture crop changed");
        }
        other => panic!("expected image, got {other:?}"),
    }
}

#[test]
fn m101_media_panel_picture_numeric_crop_and_video_fades() {
    let mut h = media_harness();

    // 1. Picture numeric crop dispatches object.set_crop.
    h.editor.selection = crate::Selection::new("sl1");
    h.editor.selection.object = Some("img1".into());
    frames(&mut h, 1);
    open_section(&mut h, Section::ObjectPicture);
    frames(&mut h, 3);
    let rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Properties)
        .expect("Properties drawn");
    let crop_left_label = h
        .scroll_right_panel_to("Crop left")
        .expect("Crop left label");
    h.set_field(egui::pos2(rect.min.x + 145.0, crop_left_label.y), "10");
    frames(&mut h, 2);

    let slide = h.editor.session.course.slide("sl1").expect("slide");
    let img = slide.object("img1").expect("img1").0;
    let crop = match &img.kind {
        coursecraft_course::ObjectKind::Image { crop, .. } => crop.expect("crop set"),
        other => panic!("expected image, got {other:?}"),
    };
    assert!((crop.x - 0.1).abs() < 1e-3, "crop.x = {}", crop.x);
    assert!((crop.w - 0.9).abs() < 1e-3, "crop.w = {}", crop.w);
    assert!(
        (img.frame.x - 120.0).abs() < 0.5,
        "frame.x = {}",
        img.frame.x
    );

    // 2. Video fades dispatch object.set_media.
    h.editor.selection = crate::Selection::new("sl1");
    h.editor.selection.object = Some("vid1".into());
    frames(&mut h, 1);
    open_section(&mut h, Section::ObjectVideo);
    frames(&mut h, 3);
    let rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Properties)
        .expect("Properties drawn");
    let fade_in_label = h.scroll_right_panel_to("Fade in").expect("Fade in label");
    h.set_field(egui::pos2(rect.min.x + 145.0, fade_in_label.y), "1.0");
    frames(&mut h, 2);

    let slide = h.editor.session.course.slide("sl1").expect("slide");
    let fade_in_ms = match &slide.object("vid1").expect("vid1").0.kind {
        coursecraft_course::ObjectKind::Video { fade_in_ms, .. } => *fade_in_ms,
        other => panic!("expected video, got {other:?}"),
    };
    assert_eq!(fade_in_ms, 1000);
}

#[test]
fn m101_media_panel_picture_compression_edits_and_undoes() {
    let mut h = media_harness();
    h.editor.selection.object = Some("img1".into());
    frames(&mut h, 1);
    open_section(&mut h, Section::ObjectPicture);
    frames(&mut h, 3);
    let rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Properties)
        .expect("Properties drawn");

    let read_compression = |h: &TestHarness| -> Option<coursecraft_course::MediaCompression> {
        let slide = h.editor.session.course.slide("sl1").expect("slide");
        match &slide.object("img1").expect("img1").0.kind {
            coursecraft_course::ObjectKind::Image { compression, .. } => *compression,
            other => panic!("expected image, got {other:?}"),
        }
    };
    assert_eq!(read_compression(&h), None);

    let comp_label = h
        .scroll_right_panel_to("Compression")
        .expect("Compression label");
    let find_combo = |h: &mut TestHarness, current: &str| {
        h.find_texts(current)
            .into_iter()
            .find(|p| rect.contains(*p) && (p.y - comp_label.y).abs() < 16.0)
            .unwrap_or_else(|| panic!("Compression combo showing {current:?}"))
    };

    let u0 = h.editor.undo_len_for_test();
    let combo_pos = find_combo(&mut h, "Course setting");
    h.click_at(combo_pos);
    frames(&mut h, 2);
    let light_opt = h.find_text("Light").expect("Light option");
    h.click_at(light_opt);
    frames(&mut h, 2);
    assert_eq!(
        read_compression(&h),
        Some(coursecraft_course::MediaCompression::Light)
    );
    assert_eq!(h.editor.undo_len_for_test(), u0 + 1, "Light = 1 undo step");

    let combo_pos = find_combo(&mut h, "Light");
    h.click_at(combo_pos);
    frames(&mut h, 2);
    let original_opt = h.find_text("Original").expect("Original option");
    h.click_at(original_opt);
    frames(&mut h, 2);
    assert_eq!(
        read_compression(&h),
        Some(coursecraft_course::MediaCompression::Original)
    );
    assert_eq!(
        h.editor.undo_len_for_test(),
        u0 + 2,
        "Original = 1 undo step"
    );

    let combo_pos = find_combo(&mut h, "Original");
    h.click_at(combo_pos);
    frames(&mut h, 2);
    let course_opt = h
        .find_texts("Course setting")
        .into_iter()
        .find(|p| !rect.contains(*p) || (p.y - comp_label.y).abs() >= 16.0)
        .expect("Course setting option in popup");
    h.click_at(course_opt);
    frames(&mut h, 2);
    assert_eq!(read_compression(&h), None);
    assert_eq!(
        h.editor.undo_len_for_test(),
        u0 + 3,
        "Course setting = 1 undo step"
    );

    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    assert_eq!(
        read_compression(&h),
        Some(coursecraft_course::MediaCompression::Original)
    );
    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    assert_eq!(
        read_compression(&h),
        Some(coursecraft_course::MediaCompression::Light)
    );
    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    assert_eq!(read_compression(&h), None);

    assert!(
        h.editor
            .run(
                "object.lock",
                serde_json::json!({ "slide": "sl1", "object": "img1", "locked": true }),
            )
            .is_some()
    );
    frames(&mut h, 2);
    let combo_pos = find_combo(&mut h, "Course setting");
    assert!(
        h.last_widgets
            .iter()
            .any(|w| w.bounds.contains(combo_pos) && w.disabled),
        "Compression combo must be disabled when picture is locked"
    );
}

#[test]
fn m101_media_panel_and_ribbon_video_controls_edit_undo_and_guards() {
    use coursecraft_course::VideoControls;

    let mut h = media_harness();
    h.editor.selection.object = Some("vid1".into());
    frames(&mut h, 1);
    open_section(&mut h, Section::ObjectVideo);
    frames(&mut h, 4);
    let rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Properties)
        .expect("Properties drawn");

    let read_controls = |h: &TestHarness| -> VideoControls {
        let slide = h.editor.session.course.slide("sl1").expect("slide");
        match &slide.object("vid1").expect("vid1").0.kind {
            coursecraft_course::ObjectKind::Video { controls, .. } => *controls,
            other => panic!("expected video, got {other:?}"),
        }
    };
    assert_eq!(read_controls(&h), VideoControls::None);

    let ctrl_label = h
        .scroll_right_panel_to("Player controls")
        .expect("Player controls label");
    let find_combo = |h: &mut TestHarness, current: &str| {
        h.find_texts(current)
            .into_iter()
            .find(|p| rect.contains(*p) && (p.y - ctrl_label.y).abs() < 16.0)
            .unwrap_or_else(|| panic!("Player controls combo showing {current:?}"))
    };

    let u0 = h.editor.undo_len_for_test();
    let combo_pos = find_combo(&mut h, "None");
    h.click_at(combo_pos);
    frames(&mut h, 2);
    let on_hover_opt = h.find_text("On hover").expect("On hover option");
    h.click_at(on_hover_opt);
    frames(&mut h, 2);
    assert_eq!(read_controls(&h), VideoControls::OnHover);
    assert_eq!(
        h.editor.undo_len_for_test(),
        u0 + 1,
        "On hover = 1 undo step"
    );

    let combo_pos = find_combo(&mut h, "On hover");
    h.click_at(combo_pos);
    frames(&mut h, 2);
    let always_opt = h.find_text("Always").expect("Always option");
    h.click_at(always_opt);
    frames(&mut h, 2);
    assert_eq!(read_controls(&h), VideoControls::Always);
    assert_eq!(h.editor.undo_len_for_test(), u0 + 2, "Always = 1 undo step");

    let combo_pos = find_combo(&mut h, "Always");
    h.click_at(combo_pos);
    frames(&mut h, 2);
    let none_opt = h
        .find_texts("None")
        .into_iter()
        .find(|p| !rect.contains(*p) || (p.y - ctrl_label.y).abs() >= 16.0)
        .expect("None option in popup");
    h.click_at(none_opt);
    frames(&mut h, 2);
    assert_eq!(read_controls(&h), VideoControls::None);
    assert_eq!(h.editor.undo_len_for_test(), u0 + 3, "None = 1 undo step");

    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    assert_eq!(read_controls(&h), VideoControls::Always);
    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    assert_eq!(read_controls(&h), VideoControls::OnHover);
    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    assert_eq!(read_controls(&h), VideoControls::None);

    // Ribbon Video Tools › Video Options › Video Controls menu.
    h.editor.ui.ribbon.tab = "video_options";
    frames(&mut h, 2);
    assert!(
        crate::ribbon::contextual::available(
            &h.editor,
            crate::ribbon::spec::ContextOp::VideoControls
        )
        .is_ok()
    );
    let ribbon_btn = h
        .find_text_in("Video Controls", h.editor.ui.ribbon.rect)
        .expect("Video Controls ribbon button");
    h.click_at(ribbon_btn);
    frames(&mut h, 2);
    let on_hover_menu = h
        .find_texts("On hover")
        .into_iter()
        .find(|p| !rect.contains(*p))
        .expect("On hover menu item");
    h.click_at(on_hover_menu);
    frames(&mut h, 2);
    assert_eq!(read_controls(&h), VideoControls::OnHover);

    // Locked video disables both Media panel combo and ribbon op.
    assert!(
        h.editor
            .run(
                "object.lock",
                serde_json::json!({ "slide": "sl1", "object": "vid1", "locked": true }),
            )
            .is_some()
    );
    frames(&mut h, 2);
    let combo_pos = find_combo(&mut h, "On hover");
    assert!(
        h.last_widgets
            .iter()
            .any(|w| w.bounds.contains(combo_pos) && w.disabled),
        "Player controls combo must be disabled when video is locked"
    );
    assert!(
        crate::ribbon::contextual::available(
            &h.editor,
            crate::ribbon::spec::ContextOp::VideoControls
        )
        .is_err()
    );
    assert!(
        h.editor
            .run(
                "object.lock",
                serde_json::json!({ "slide": "sl1", "object": "vid1", "locked": false }),
            )
            .is_some()
    );

    // Edit-State Mode disables both Media panel combo and ribbon op.
    assert!(
        h.editor
            .run(
                "object.add_state",
                serde_json::json!({
                    "slide": "sl1",
                    "object": "vid1",
                    "state": { "name": "Hover" }
                }),
            )
            .is_some()
    );
    h.editor.enter_edit_state("sl1", "vid1", "Hover");
    open_section(&mut h, Section::ObjectVideo);
    frames(&mut h, 2);
    let combo_pos = find_combo(&mut h, "On hover");
    assert!(
        h.last_widgets
            .iter()
            .any(|w| w.bounds.contains(combo_pos) && w.disabled),
        "Player controls combo must be disabled in Edit-State Mode"
    );
    assert!(
        crate::ribbon::contextual::available(
            &h.editor,
            crate::ribbon::spec::ContextOp::VideoControls
        )
        .is_err()
    );
    h.editor.ui.editing_state = None;

    // Course settings › Text labels lists videoPlay and videoPosition.
    // Assert both the grid key (>= 2 occurrences: search box + grid row) and the
    // English label so the search box text alone cannot satisfy the check.
    h.editor.ui.show_course_settings_window = true;
    h.editor.ui.course_settings.tab = crate::course_settings::CourseSettingsTab::Labels;
    assert_text_label_listed(&mut h, "videoPlay", "Play video");
    assert_text_label_listed(&mut h, "videoPosition", "Video position");
}

fn assert_text_label_listed(h: &mut TestHarness, key: &str, english: &str) {
    h.editor.ui.course_settings.label_search = key.into();
    frames(h, 2);
    assert!(
        h.find_texts(key).len() >= 2,
        "{key} row missing in Text labels grid"
    );
    assert!(
        h.find_text(english).is_some(),
        "{english} English label missing in Text labels grid"
    );
}

#[test]
fn m101_media_panel_reachable_on_laptop_sizes() {
    let course = media_harness().editor.session.course;
    for (w, h_px) in [(1280.0, 720.0), (1366.0, 768.0), (1536.0, 864.0)] {
        let mut h = TestHarness::new_with_size(course.clone(), (w, h_px));
        h.editor.ui.dock.enabled = true;
        h.editor.ui.ribbon.visible = true;
        h.editor.selection = crate::Selection::new("sl1");
        frames(&mut h, 2);

        let checks: [(&str, panels::Section, &[&str]); 3] = [
            (
                "img1",
                Section::ObjectPicture,
                &["Scale width", "Crop left", "Compression"],
            ),
            (
                "vid1",
                Section::ObjectVideo,
                &["Volume", "Fade in", "Fade out", "Player controls"],
            ),
            ("aud1", Section::ObjectAudio, &["Volume", "Fade in", "Loop"]),
        ];

        for (obj_id, section, labels) in checks {
            h.editor.selection.object = Some(obj_id.into());
            frames(&mut h, 1);
            panels::open_at(&mut h.editor, Panel::Properties, Some(section));
            frames(&mut h, 4);
            let panel_rect = h
                .editor
                .ui
                .dock
                .rect(Panel::Properties)
                .expect("Properties drawn");
            for label in labels {
                scroll_label_into_view(&mut h, panel_rect, label);
                let (pos, clip) = find_text_clipped_in(&mut h, label, panel_rect)
                    .unwrap_or_else(|| panic!("{label} missing for {obj_id} at {w}x{h_px}"));
                assert!(
                    panel_rect.contains(pos) && clip.contains(pos),
                    "{label} at {pos:?} outside panel {panel_rect:?} / clip {clip:?} at {w}x{h_px}"
                );
                if *label == "Crop left" {
                    let control_pos = egui::pos2(panel_rect.min.x + 145.0, pos.y);
                    let widget = h
                        .last_widgets
                        .iter()
                        .find(|node| node.bounds.contains(control_pos))
                        .unwrap_or_else(|| {
                            panic!("Crop left control widget missing at {w}x{h_px}")
                        });
                    let widget_bounds = widget.bounds;
                    let (text, ctrl_pos, ctrl_clip) = find_any_text_clipped_in(
                        &mut h,
                        widget_bounds,
                    )
                    .unwrap_or_else(|| {
                        panic!(
                            "Crop left value text missing inside {widget_bounds:?} at {w}x{h_px}"
                        )
                    });
                    assert!(
                        text.starts_with('0'),
                        "expected Crop left value starting with '0', got {text:?} at {w}x{h_px}"
                    );
                    assert!(
                        panel_rect.contains_rect(widget_bounds) && ctrl_clip.contains(ctrl_pos),
                        "Crop left control {widget_bounds:?} overflows panel {panel_rect:?} or clip {ctrl_clip:?} at {w}x{h_px}"
                    );
                }
            }
        }
    }
}

/// The launcher action of the context-tab group `group`.
fn launcher_of(group: &str) -> crate::ribbon::spec::Action {
    crate::ribbon::spec::CONTEXT_TABS
        .iter()
        .flat_map(|c| c.tab.groups.iter())
        .find(|g| g.id == group)
        .and_then(|g| g.launcher)
        .unwrap_or_else(|| panic!("group {group} has a launcher"))
}

fn run_launcher(h: &mut TestHarness, group: &str) {
    let mut requests = Vec::new();
    crate::ribbon::dispatch_action(
        &mut h.editor,
        launcher_of(group),
        &h.ctx.clone(),
        &mut requests,
    );
    frames(h, 4);
}

fn select(h: &mut TestHarness, object: &str) {
    h.editor.selection = crate::Selection::new("sl1");
    h.editor.selection.object = Some(object.into());
    frames(h, 2);
}

/// How many times `label` is drawn inside the Properties panel.
fn drawn(h: &mut TestHarness, label: &str) -> usize {
    let rect = h
        .editor
        .ui
        .dock
        .rect(Panel::Properties)
        .expect("Properties drawn");
    texts_in(h, rect).iter().filter(|(t, _)| t == label).count()
}

const LAUNCHERS: [(&str, &str, Section, &[&str]); 3] = [
    (
        "picture_adjust",
        "img1",
        Section::ObjectPicture,
        &["Scale width", "Reset to original size", "Compression"],
    ),
    (
        "video_options",
        "vid1",
        Section::ObjectVideo,
        &["Fade in", "Trim start", "Compression"],
    ),
    (
        "audio_options",
        "aud1",
        Section::ObjectAudio,
        &["Fade in", "Trim start", "Compression"],
    ),
];

#[test]
fn media_launchers_open_properties_at_their_section_with_more_open() {
    for (group, object, section, labels) in LAUNCHERS {
        let mut h = media_harness();
        select(&mut h, object);
        run_launcher(&mut h, group);
        assert!(dock::is_open(&h.editor, Panel::Properties), "{group}");
        assert_eq!(h.editor.ui.properties_tab, crate::PropertiesTab::Object);
        assert!(
            !h.editor.ui.panels.sections.is_collapsed(section),
            "{group}"
        );
        assert!(h.editor.ui.panels.sections.is_more_open(section), "{group}");
        for label in labels {
            assert!(
                h.scroll_right_panel_to(label).is_some(),
                "{group}: More-only row {label} visible"
            );
        }
    }
}

#[test]
fn media_more_rows_drawn_once_and_gone_when_more_closes() {
    for (group, object, section, labels) in LAUNCHERS {
        let mut h = media_harness();
        select(&mut h, object);
        run_launcher(&mut h, group);
        for label in labels {
            h.scroll_right_panel_to(label);
            assert_eq!(drawn(&mut h, label), 1, "{group}: {label} drawn once");
        }
        // Less closes More…: the rows go and nothing else draws them.
        let less = h.scroll_right_panel_to("Less").expect("Less link");
        h.click_at(less);
        frames(&mut h, 3);
        assert!(
            !h.editor.ui.panels.sections.is_more_open(section),
            "{group}"
        );
        for label in labels {
            assert!(
                h.scroll_right_panel_to(label).is_none(),
                "{group}: {label} hidden while More… is closed"
            );
        }
    }
}

#[test]
fn media_launcher_with_another_kind_shows_hint_and_no_section() {
    for (group, hint, header) in [
        (
            "picture_adjust",
            "Select a picture to change its settings",
            "Picture",
        ),
        (
            "video_options",
            "Select a video to change its settings",
            "Video",
        ),
        (
            "audio_options",
            "Select an audio clip to change its settings",
            "Audio",
        ),
    ] {
        let mut h = media_harness();
        // A video stands in for "not that kind"; for Video itself a picture does.
        select(
            &mut h,
            if group == "video_options" {
                "img1"
            } else {
                "vid1"
            },
        );
        run_launcher(&mut h, group);
        assert_eq!(h.editor.ui.properties_tab, crate::PropertiesTab::Object);
        assert!(dock::is_open(&h.editor, Panel::Properties), "{group}");
        assert!(
            h.find_text_containing(hint).is_some(),
            "{group}: hint shown"
        );
        let rect = h.editor.ui.dock.rect(Panel::Properties).expect("drawn");
        // The hint sits where the section would; no section of that name is drawn.
        assert!(
            !texts_in(&mut h, rect)
                .iter()
                .any(|(t, _)| t == header && !hint.contains(t)),
            "{group}: no {header} section"
        );
    }
}

#[test]
fn picture_more_scale_dispatches_set_frame_and_undoes() {
    let mut h = media_harness();
    select(&mut h, "img1");
    run_launcher(&mut h, "picture_adjust");
    let rect = h.editor.ui.dock.rect(Panel::Properties).expect("drawn");
    let label = h.scroll_right_panel_to("Scale width").expect("Scale width");
    let frame_w = |h: &TestHarness| {
        h.editor
            .session
            .course
            .slide("sl1")
            .and_then(|s| s.object("img1").map(|(o, _)| o.frame.w))
            .expect("img1")
    };
    assert!((frame_w(&h) - 200.0).abs() < 0.01);
    let before = h.editor.undo_len_for_test();
    h.set_field(egui::pos2(rect.min.x + 145.0, label.y), "150");
    frames(&mut h, 2);
    assert!((frame_w(&h) - 300.0).abs() < 0.5, "w = {}", frame_w(&h));
    assert_eq!(h.editor.undo_len_for_test(), before + 1, "one undo step");
    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    assert!(
        (frame_w(&h) - 200.0).abs() < 0.01,
        "undo restores the frame"
    );
}
