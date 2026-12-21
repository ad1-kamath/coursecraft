//! Headless tests for the desktop preview window: backdrop dimming,
//! edge/corner resizing with min/max clamps, session size persistence,
//! full screen toggle + Esc order, and slide scaling + variables panel fit.

use crate::preview::{
    PREVIEW_BACKDROP_COLOR, PREVIEW_MARGIN, PREVIEW_MIN_HEIGHT, PREVIEW_MIN_WIDTH,
};
use crate::test_harness::TestHarness;
use coursecraft_course::Course;
use egui::{Color32, Key, Modifiers, Rect, pos2, vec2};

fn test_course() -> Course {
    let json = r#"{
        "schema_version": 1,
        "id": "preview-window-test",
        "title": "Preview Window Test",
        "slide_size": { "w": 1280, "h": 720 },
        "variables": [
            { "name": "score", "value": 42 },
            { "name": "answered", "value": false }
        ],
        "scenes": [
            {
                "id": "sc-1",
                "title": "Main",
                "slides": [
                    {
                        "id": "s-1",
                        "title": "Slide 1",
                        "duration_ms": 5000,
                        "objects": [
                            {
                                "id": "txt-1",
                                "kind": { "type": "text", "text": "Score: %score%" },
                                "frame": { "x": 80, "y": 80, "w": 400, "h": 60 }
                            }
                        ],
                        "triggers": []
                    }
                ]
            }
        ]
    }"#;
    Course::from_json(json).expect("valid course")
}

fn open_preview(harness: &mut TestHarness) -> Rect {
    harness.editor.open_preview();
    for _ in 0..3 {
        harness.idle_frame();
    }
    harness
        .editor
        .preview
        .as_ref()
        .and_then(|p| p.window_rect)
        .expect("preview window_rect")
}

fn current_rect(harness: &TestHarness) -> Rect {
    harness
        .editor
        .preview
        .as_ref()
        .and_then(|p| p.window_rect)
        .expect("preview window_rect")
}

fn find_rect_with_fill(shape: &egui::epaint::Shape, fill: Color32) -> Option<Rect> {
    match shape {
        egui::epaint::Shape::Rect(r)
            if r.fill == fill && r.rect.width() >= 1279.0 && r.rect.height() >= 799.0 =>
        {
            Some(r.rect)
        }
        egui::epaint::Shape::Vec(v) => v.iter().find_map(|s| find_rect_with_fill(s, fill)),
        _ => None,
    }
}

#[test]
fn preview_backdrop_dims_to_80_percent_black_in_dark_and_light_themes() {
    for pref in [
        coursecraft_render::ThemePref::Dark,
        coursecraft_render::ThemePref::Light,
    ] {
        let mut harness = TestHarness::new_with_size(test_course(), (1280.0, 800.0));
        harness.editor.set_theme_pref(pref);
        open_preview(&mut harness);
        let shapes = harness.frame_shapes(Vec::new());
        let expected_alpha = PREVIEW_BACKDROP_COLOR.a();
        assert!(
            (200..=210).contains(&expected_alpha),
            "backdrop alpha should be ~80% (204), got {expected_alpha}"
        );
        let backdrop_rect = shapes.iter().find_map(|clipped| {
            find_rect_with_fill(&clipped.shape, Color32::from_black_alpha(expected_alpha))
        });
        assert!(
            backdrop_rect.is_some(),
            "theme {pref:?}: expected full-screen ~80% black backdrop rect"
        );
    }
}

#[test]
fn preview_window_resizes_from_all_edges_and_corners_with_min_max_clamps() {
    let mut harness = TestHarness::new_with_size(test_course(), (1440.0, 900.0));
    let initial = open_preview(&mut harness);

    // Drag each of the 4 edges outward by 40px and verify only that edge moves.
    harness.drag_by(
        pos2(initial.min.x, initial.center().y),
        vec2(-40.0, 0.0),
        4,
        Modifiers::NONE,
    );
    let after_left = current_rect(&harness);
    assert!(
        (after_left.min.x - (initial.min.x - 40.0)).abs() < 2.0,
        "left edge: {after_left:?}"
    );
    assert!((after_left.max.x - initial.max.x).abs() < 0.5);

    harness.drag_by(
        pos2(after_left.max.x, after_left.center().y),
        vec2(40.0, 0.0),
        4,
        Modifiers::NONE,
    );
    let after_right = current_rect(&harness);
    assert!(
        (after_right.max.x - (after_left.max.x + 40.0)).abs() < 2.0,
        "right edge: {after_right:?}"
    );
    assert!((after_right.min.x - after_left.min.x).abs() < 0.5);

    harness.drag_by(
        pos2(after_right.center().x, after_right.min.y),
        vec2(0.0, -30.0),
        4,
        Modifiers::NONE,
    );
    let after_top = current_rect(&harness);
    assert!(
        (after_top.min.y - (after_right.min.y - 30.0)).abs() < 2.0,
        "top edge: {after_top:?}"
    );
    assert!((after_top.max.y - after_right.max.y).abs() < 0.5);

    harness.drag_by(
        pos2(after_top.center().x, after_top.max.y),
        vec2(0.0, 30.0),
        4,
        Modifiers::NONE,
    );
    let after_bottom = current_rect(&harness);
    assert!(
        (after_bottom.max.y - (after_top.max.y + 30.0)).abs() < 2.0,
        "bottom edge: {after_bottom:?}"
    );
    assert!((after_bottom.min.y - after_top.min.y).abs() < 0.5);

    // Drag each of the 4 corners inward by 20px and verify both adjacent edges move.
    harness.drag_by(
        pos2(after_bottom.min.x, after_bottom.min.y),
        vec2(20.0, 20.0),
        4,
        Modifiers::NONE,
    );
    let after_tl = current_rect(&harness);
    assert!((after_tl.min.x - (after_bottom.min.x + 20.0)).abs() < 2.0);
    assert!((after_tl.min.y - (after_bottom.min.y + 20.0)).abs() < 2.0);

    harness.drag_by(
        pos2(after_tl.max.x, after_tl.min.y),
        vec2(-20.0, 20.0),
        4,
        Modifiers::NONE,
    );
    let after_tr = current_rect(&harness);
    assert!((after_tr.max.x - (after_tl.max.x - 20.0)).abs() < 2.0);
    assert!((after_tr.min.y - (after_tl.min.y + 20.0)).abs() < 2.0);

    harness.drag_by(
        pos2(after_tr.min.x, after_tr.max.y),
        vec2(20.0, -20.0),
        4,
        Modifiers::NONE,
    );
    let after_bl = current_rect(&harness);
    assert!((after_bl.min.x - (after_tr.min.x + 20.0)).abs() < 2.0);
    assert!((after_bl.max.y - (after_tr.max.y - 20.0)).abs() < 2.0);

    harness.drag_by(
        pos2(after_bl.max.x, after_bl.max.y),
        vec2(-20.0, -20.0),
        4,
        Modifiers::NONE,
    );
    let after_br = current_rect(&harness);
    assert!((after_br.max.x - (after_bl.max.x - 20.0)).abs() < 2.0);
    assert!((after_br.max.y - (after_bl.max.y - 20.0)).abs() < 2.0);

    // Drag far outward to test max bounds clamp (screen shrunk by PREVIEW_MARGIN).
    harness.drag_by(
        pos2(after_br.min.x, after_br.min.y),
        vec2(-500.0, -500.0),
        5,
        Modifiers::NONE,
    );
    let r1 = current_rect(&harness);
    harness.drag_by(
        pos2(r1.max.x, r1.max.y),
        vec2(500.0, 500.0),
        5,
        Modifiers::NONE,
    );
    let maxed = current_rect(&harness);
    assert!(
        (maxed.min.x - PREVIEW_MARGIN).abs() < 1.0,
        "maxed={maxed:?}"
    );
    assert!(
        (maxed.min.y - PREVIEW_MARGIN).abs() < 1.0,
        "maxed={maxed:?}"
    );
    assert!(
        (maxed.max.x - (1440.0 - PREVIEW_MARGIN)).abs() < 1.0,
        "maxed={maxed:?}"
    );
    assert!(
        (maxed.max.y - (900.0 - PREVIEW_MARGIN)).abs() < 1.0,
        "maxed={maxed:?}"
    );

    // Drag far inward to test min size clamp.
    harness.drag_by(
        pos2(maxed.max.x, maxed.max.y),
        vec2(-1200.0, -800.0),
        6,
        Modifiers::NONE,
    );
    let minned = current_rect(&harness);
    assert!(
        (minned.width() - PREVIEW_MIN_WIDTH).abs() < 1.0,
        "minned={minned:?}"
    );
    assert!(
        (minned.height() - PREVIEW_MIN_HEIGHT).abs() < 1.0,
        "minned={minned:?}"
    );

    // Resize to a custom size, close preview, reopen, and verify size is remembered.
    harness.drag_by(
        pos2(minned.max.x, minned.max.y),
        vec2(220.0, 140.0),
        4,
        Modifiers::NONE,
    );
    let custom = current_rect(&harness);
    harness.press(Key::Escape, Modifiers::NONE);
    harness.idle_frame();
    assert!(harness.editor.preview.is_none());

    let reopened = open_preview(&mut harness);
    assert!(
        (reopened.width() - custom.width()).abs() < 1.0
            && (reopened.height() - custom.height()).abs() < 1.0,
        "remembered size mismatch: custom={:?} reopened={:?}",
        custom.size(),
        reopened.size()
    );
}

#[test]
fn preview_fullscreen_toggle_and_esc_order() {
    let mut harness = TestHarness::new_with_size(test_course(), (1280.0, 800.0));
    let initial = open_preview(&mut harness);

    // Toggle full screen via F11 while preview has focus.
    harness.press(Key::F11, Modifiers::NONE);
    harness.idle_frame();
    assert!(
        harness
            .editor
            .preview
            .as_ref()
            .is_some_and(|p| p.fullscreen)
    );
    let fs_rect = current_rect(&harness);
    assert!((fs_rect.width() - 1280.0).abs() < 1.0 && (fs_rect.height() - 800.0).abs() < 1.0);

    // First Esc leaves full screen, does not close preview.
    harness.press(Key::Escape, Modifiers::NONE);
    harness.idle_frame();
    assert!(harness.editor.preview.is_some());
    assert!(
        !harness
            .editor
            .preview
            .as_ref()
            .is_some_and(|p| p.fullscreen)
    );
    let restored = current_rect(&harness);
    assert!((restored.width() - initial.width()).abs() < 1.0);

    // Toggle full screen via Cmd+Ctrl+F.
    harness.press(Key::F, Modifiers::MAC_CMD | Modifiers::CTRL);
    harness.idle_frame();
    assert!(
        harness
            .editor
            .preview
            .as_ref()
            .is_some_and(|p| p.fullscreen)
    );

    // Clicking near the edge while full screen does not close preview.
    harness.click_at(pos2(5.0, 5.0));
    harness.idle_frame();
    assert!(harness.editor.preview.is_some());

    // First Esc exits full screen; second Esc closes preview.
    harness.press(Key::Escape, Modifiers::NONE);
    harness.idle_frame();
    assert!(harness.editor.preview.is_some());
    assert!(
        !harness
            .editor
            .preview
            .as_ref()
            .is_some_and(|p| p.fullscreen)
    );

    harness.press(Key::Escape, Modifiers::NONE);
    harness.idle_frame();
    assert!(harness.editor.preview.is_none());

    // Reopen and toggle full screen via the title-bar button.
    open_preview(&mut harness);
    let fs_btn = harness
        .find_icon(coursecraft_render::Icon::CornersOut)
        .expect("Full screen button in preview title bar");
    harness.click_at(fs_btn);
    harness.idle_frame();
    assert!(
        harness
            .editor
            .preview
            .as_ref()
            .is_some_and(|p| p.fullscreen)
    );
    let exit_btn = harness
        .find_icon(coursecraft_render::Icon::CornersIn)
        .expect("Exit full screen button in preview title bar");
    harness.click_at(exit_btn);
    harness.idle_frame();
    assert!(
        !harness
            .editor
            .preview
            .as_ref()
            .is_some_and(|p| p.fullscreen)
    );
}

#[test]
fn preview_slide_scales_and_variables_panel_fits_at_three_sizes() {
    let mut harness = TestHarness::new_with_size(test_course(), (1440.0, 900.0));
    open_preview(&mut harness);
    harness.press(Key::F3, Modifiers::NONE);
    for _ in 0..3 {
        harness.idle_frame();
    }

    // 1. Default size (~960x640)
    let default_rect = current_rect(&harness);
    let default_slide = harness
        .editor
        .preview
        .as_ref()
        .expect("preview")
        .frame
        .slide_rect()
        .expect("default slide_rect");

    // 2. Minimum size (480x320)
    harness.drag_by(
        pos2(default_rect.max.x, default_rect.max.y),
        vec2(-600.0, -400.0),
        6,
        Modifiers::NONE,
    );
    harness.idle_frame();
    let min_rect = current_rect(&harness);
    let min_slide = harness
        .editor
        .preview
        .as_ref()
        .expect("preview")
        .frame
        .slide_rect()
        .expect("min slide_rect");
    let score_pos_min = harness.find_text("score").expect("score in min preview");
    assert!(
        min_rect.contains(score_pos_min),
        "variables panel must stay inside min preview"
    );

    // 3. Full screen (1440x900)
    harness.press(Key::F11, Modifiers::NONE);
    for _ in 0..2 {
        harness.idle_frame();
    }
    let fs_rect = current_rect(&harness);
    let fs_slide = harness
        .editor
        .preview
        .as_ref()
        .expect("preview")
        .frame
        .slide_rect()
        .expect("fs slide_rect");
    let score_pos_fs = harness.find_text("score").expect("score in fs preview");
    assert!(
        fs_rect.contains(score_pos_fs),
        "variables panel must stay inside fs preview"
    );

    // Slide scales monotonically and preserves 16:9 aspect ratio at all 3 sizes.
    assert!(min_slide.width() < default_slide.width());
    assert!(default_slide.width() < fs_slide.width());
    for s in [min_slide, default_slide, fs_slide] {
        let aspect = s.width() / s.height();
        assert!(
            (aspect - 16.0 / 9.0).abs() < 0.02,
            "expected 16:9 aspect, got {aspect}"
        );
    }
}

#[test]
fn preview_player_strip_fullscreen_button_toggles_preview_fullscreen() {
    let mut harness = TestHarness::new_with_size(test_course(), (1280.0, 800.0));
    open_preview(&mut harness);
    let fs_rect = harness
        .editor
        .preview
        .as_ref()
        .expect("preview")
        .frame
        .chrome_rect(&coursecraft_render::ChromeButton::Fullscreen)
        .expect("player strip fullscreen button should be enabled in preview");

    harness.click_at(fs_rect.center());
    harness.idle_frame();
    assert!(
        harness
            .editor
            .preview
            .as_ref()
            .is_some_and(|p| p.fullscreen),
        "clicking player strip fullscreen button must enter fullscreen"
    );

    let fs_rect2 = harness
        .editor
        .preview
        .as_ref()
        .expect("preview")
        .frame
        .chrome_rect(&coursecraft_render::ChromeButton::Fullscreen)
        .expect("player strip fullscreen button");
    harness.click_at(fs_rect2.center());
    harness.idle_frame();
    assert!(
        harness
            .editor
            .preview
            .as_ref()
            .is_some_and(|p| !p.fullscreen),
        "clicking player strip fullscreen button again must exit fullscreen"
    );
}

#[test]
fn preview_escape_hierarchy_closes_speed_popup_drawer_lightbox_before_preview() {
    let mut course = test_course();
    // Add a second slide and a button on slide 1 that opens slide 2 as a lightbox.
    let mut slide2 = course.scenes[0].slides[0].clone();
    slide2.id = "s2".into();
    slide2.title = "Lightbox Slide".into();
    course.scenes[0].slides.push(slide2);
    course.scenes[0].slides[0]
        .triggers
        .push(coursecraft_course::Trigger {
            when: coursecraft_course::Event::Click {
                object: "txt-1".into(),
            },
            action: coursecraft_course::Action::LightboxSlide { slide: "s2".into() },
            condition: None,
            disabled: false,
        });

    let mut harness = TestHarness::new_with_size(course, (1280.0, 800.0));
    harness.editor.open_preview_at(None);
    for _ in 0..3 {
        harness.idle_frame();
    }

    // 1. Speed popup open -> Esc closes speed popup, preview stays open.
    let speed_rect = harness
        .editor
        .preview
        .as_ref()
        .expect("preview")
        .frame
        .chrome_rect(&coursecraft_render::ChromeButton::Speed)
        .expect("speed button");
    harness.click_at(speed_rect.center());
    harness.idle_frame();
    assert!(harness.find_text("2×").is_some(), "speed popup should open");
    harness.press(Key::Escape, Modifiers::NONE);
    harness.idle_frame();
    assert!(
        harness.editor.preview.is_some(),
        "Esc must close speed popup without closing preview"
    );
    assert!(
        harness.find_text("2×").is_none(),
        "speed popup should close"
    );

    // 2. Drawer open -> Esc closes drawer, preview stays open.
    let outline_rect = harness
        .editor
        .preview
        .as_ref()
        .expect("preview")
        .frame
        .chrome_rect(&coursecraft_render::ChromeButton::Outline)
        .expect("outline button");
    harness.click_at(outline_rect.center());
    harness.idle_frame();
    assert!(
        harness
            .editor
            .preview
            .as_ref()
            .is_some_and(|p| p.frame.drawer_open())
    );
    harness.press(Key::Escape, Modifiers::NONE);
    harness.idle_frame();
    assert!(
        harness.editor.preview.is_some(),
        "Esc must close drawer without closing preview"
    );
    assert!(
        harness
            .editor
            .preview
            .as_ref()
            .is_some_and(|p| !p.frame.drawer_open())
    );
    // Let the drawer close animation finish so the scrim no longer covers the slide.
    for _ in 0..20 {
        harness.idle_frame();
    }

    // 3. Lightbox open -> Esc closes lightbox, preview stays open.
    let s_rect = harness
        .editor
        .preview
        .as_ref()
        .and_then(|p| p.frame.slide_rect())
        .expect("slide_rect");
    let txt_pos = s_rect.min
        + egui::vec2(
            s_rect.width() * (280.0 / 1280.0),
            s_rect.height() * (110.0 / 720.0),
        );
    harness.click_at(txt_pos);
    harness.idle_frame();
    assert!(
        harness.editor.preview.as_ref().is_some_and(|p| p
            .frame
            .chrome_rect(&coursecraft_render::ChromeButton::CloseLightbox)
            .is_some()),
        "lightbox should be open"
    );
    harness.press(Key::Escape, Modifiers::NONE);
    harness.idle_frame();
    assert!(
        harness.editor.preview.is_some(),
        "Esc must close lightbox without closing preview"
    );
    assert!(
        harness.editor.preview.as_ref().is_some_and(|p| p
            .frame
            .chrome_rect(&coursecraft_render::ChromeButton::CloseLightbox)
            .is_none()),
        "lightbox should close on Esc"
    );

    // 4. Clean slide -> Esc closes preview.
    harness.press(Key::Escape, Modifiers::NONE);
    harness.idle_frame();
    assert!(
        harness.editor.preview.is_none(),
        "Esc on clean slide closes preview"
    );
}

fn shape_has_text(shape: &egui::epaint::Shape, needle: &str) -> bool {
    match shape {
        egui::epaint::Shape::Text(t) => t.galley.text() == needle,
        egui::epaint::Shape::Vec(v) => v.iter().any(|s| shape_has_text(s, needle)),
        _ => false,
    }
}

fn preview_match_combo_centers(harness: &TestHarness) -> Vec<egui::Pos2> {
    let preview = harness.editor.preview.as_ref().expect("preview open");
    let t = preview.view.last_transform().expect("preview transform");
    let scale = t.scale();
    preview
        .view
        .last_items()
        .iter()
        .filter_map(|item| {
            let coursecraft_render::Visual::MatchRow { .. } = &item.visual else {
                return None;
            };
            let row = t.to_screen_rect(item.rect);
            let combo_w = (row.width() * 0.46).max(1.0);
            let combo_h = (row.height() - 12.0 * scale).max(1.0);
            let combo_rect = Rect::from_min_size(
                pos2(row.max.x - combo_w - 8.0 * scale, row.min.y + 6.0 * scale),
                vec2(combo_w, combo_h),
            );
            Some(combo_rect.center())
        })
        .collect()
}

/// A preview opened on a slide plays the transition into it; its controls work after it.
fn let_transition_end(harness: &mut TestHarness) {
    for _ in 0..5 {
        harness.idle_frame();
    }
    for _ in 0..600 {
        let running = harness
            .editor
            .preview
            .as_ref()
            .is_some_and(|p| p.view.transition_active());
        if !running {
            break;
        }
        harness.idle_frame();
    }
    harness.idle_frame();
}

fn pick_matching_option_in_preview(
    harness: &mut TestHarness,
    combo_pos: egui::Pos2,
    prompt: &str,
    option_text: &str,
) {
    harness.click_at(combo_pos);
    harness.idle_frame();
    let open_shapes = harness.frame_shapes(vec![]);
    assert!(
        egui::Popup::is_any_open(&harness.ctx),
        "clicking matching dropdown at {combo_pos:?} must open popup"
    );
    let opt_idx = open_shapes
        .iter()
        .rposition(|c| shape_has_text(&c.shape, option_text));
    let prompt_idx = open_shapes
        .iter()
        .position(|c| shape_has_text(&c.shape, prompt));
    assert!(
        opt_idx.is_some() && opt_idx > prompt_idx,
        "matching dropdown popup ({option_text:?}, shape {opt_idx:?}) must paint above preview slide ({prompt:?}, shape {prompt_idx:?})"
    );
    let opt_pos = harness
        .find_text_last(option_text)
        .expect("matching option text in open popup");
    let top_layer = harness.ctx.layer_id_at(opt_pos);
    assert_ne!(
        top_layer,
        Some(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::unique("preview_window")
        )),
        "matching popup at {opt_pos:?} must be above preview_window in hit-test order"
    );
    harness.click_at(opt_pos);
    harness.idle_frame();
}

#[test]
fn matching_dropdown_opens_above_preview_handles_escape_and_reopens() {
    let json = include_str!("../../../examples/feature-tour/course.json");
    let course = Course::from_json(json).expect("valid feature-tour course");
    let mut harness = TestHarness::new_with_size(course, (1280.0, 800.0));
    harness.editor.open_preview_at(Some("q-match"));
    let_transition_end(&mut harness);

    let prompt = "Match each feature to what it does.";
    let chooses = harness.find_texts(coursecraft_render::compose::MATCH_PLACEHOLDER);
    assert_eq!(
        chooses.len(),
        3,
        "expected 3 matching Choose… controls in preview"
    );

    // 1. Open row 2's dropdown; ArrowDown must not silently mutate row 1.
    harness.click_at(chooses[1]);
    harness.idle_frame();
    assert!(egui::Popup::is_any_open(&harness.ctx));
    harness.press(Key::ArrowDown, Modifiers::NONE);
    harness.idle_frame();
    let p1_after_arrow = harness
        .editor
        .preview
        .as_ref()
        .and_then(|p| p.state.as_ref())
        .and_then(|s| s.matches.get("p1").cloned());
    assert_eq!(
        p1_after_arrow, None,
        "ArrowDown while row 2's dropdown is open must not mutate row 1"
    );

    // 2. Pressing Escape while a matching dropdown is open closes ONLY the dropdown, not Preview.
    harness.press(Key::Escape, Modifiers::NONE);
    harness.idle_frame();
    assert!(
        harness.editor.preview.is_some(),
        "Escape while matching dropdown is open must not close preview"
    );
    assert!(
        !egui::Popup::is_any_open(&harness.ctx),
        "Escape must close the matching dropdown"
    );

    // 3. Clicking dimmed backdrop while a dropdown is open closes ONLY the dropdown, not Preview.
    harness.click_at(chooses[0]);
    harness.idle_frame();
    assert!(egui::Popup::is_any_open(&harness.ctx));
    harness.click_at(pos2(5.0, 5.0));
    harness.idle_frame();
    assert!(
        harness.editor.preview.is_some(),
        "clicking backdrop while matching dropdown is open must not close preview"
    );
    assert!(
        !egui::Popup::is_any_open(&harness.ctx),
        "clicking backdrop must close the matching dropdown"
    );

    // 4. Reopen row 1 (testing second open after close) and pick all 3 pairs.
    pick_matching_option_in_preview(
        &mut harness,
        chooses[0],
        prompt,
        "Runs an action when something happens",
    );
    pick_matching_option_in_preview(
        &mut harness,
        chooses[1],
        prompt,
        "Changes how an object looks",
    );
    pick_matching_option_in_preview(
        &mut harness,
        chooses[2],
        prompt,
        "Opens a pop-up on a picture",
    );
    let matches = harness
        .editor
        .preview
        .as_ref()
        .and_then(|p| p.state.as_ref())
        .map(|s| s.matches.clone())
        .unwrap_or_default();
    assert_eq!(matches.get("p1").map(String::as_str), Some("p1"));
    assert_eq!(matches.get("p2").map(String::as_str), Some("p2"));
    assert_eq!(matches.get("p3").map(String::as_str), Some("p3"));

    // 5. Fullscreen Esc hierarchy: dropdown -> fullscreen -> preview.
    harness.press(Key::F11, Modifiers::NONE);
    harness.idle_frame();
    assert!(
        harness
            .editor
            .preview
            .as_ref()
            .is_some_and(|p| p.fullscreen)
    );
    let row1_fs = harness
        .find_text("Runs an action when something happens")
        .expect("selected p1 combo in fullscreen");
    harness.click_at(row1_fs);
    harness.idle_frame();
    assert!(egui::Popup::is_any_open(&harness.ctx));
    harness.press(Key::Escape, Modifiers::NONE);
    harness.idle_frame();
    assert!(
        harness
            .editor
            .preview
            .as_ref()
            .is_some_and(|p| p.fullscreen),
        "first Esc closes matching dropdown, keeping fullscreen"
    );
    assert!(!egui::Popup::is_any_open(&harness.ctx));
    harness.press(Key::Escape, Modifiers::NONE);
    harness.idle_frame();
    assert!(
        harness
            .editor
            .preview
            .as_ref()
            .is_some_and(|p| !p.fullscreen),
        "second Esc leaves fullscreen"
    );
    harness.press(Key::Escape, Modifiers::NONE);
    harness.idle_frame();
    assert!(harness.editor.preview.is_none(), "third Esc closes preview");
}

#[test]
fn matching_dropdown_works_across_all_examples_and_freshly_inserted_question() {
    let cases = [
        (
            "showcase",
            include_str!("../../../examples/showcase/course.json"),
            "s-q-mat",
            "p-scorm",
            "SCORM 1.2 data model and manifest",
        ),
        (
            "healthy-habits",
            include_str!("../../../examples/healthy-habits/course.json"),
            "q6",
            "p1",
            "Start of the day",
        ),
        (
            "reference-course",
            include_str!("../../../examples/reference-course/course.json"),
            "s12-q-match",
            "m1",
            "R1",
        ),
    ];

    for (name, json, slide_id, pair_id, right_text) in cases {
        let course = Course::from_json(json).expect("valid example course");
        let prompt = course
            .slide(slide_id)
            .and_then(|s| s.question.as_ref())
            .map(|q| q.prompt.clone())
            .expect("matching slide prompt");
        let mut harness = TestHarness::new_with_size(course, (1280.0, 800.0));
        harness.editor.open_preview_at(Some(slide_id));
        let_transition_end(&mut harness);
        let chooses = preview_match_combo_centers(&harness);
        assert!(
            !chooses.is_empty(),
            "{name}: expected matching Choose… controls in preview"
        );
        pick_matching_option_in_preview(&mut harness, chooses[0], &prompt, right_text);
        let picked = harness
            .editor
            .preview
            .as_ref()
            .and_then(|p| p.state.as_ref())
            .and_then(|s| s.matches.get(pair_id).cloned());
        assert_eq!(
            picked.as_deref(),
            Some(pair_id),
            "{name}: clicking option in preview dropdown must select {pair_id}"
        );
    }

    // Freshly inserted matching question via the editor toolbar command.
    let mut harness = TestHarness::new_with_size(test_course(), (1280.0, 800.0));
    harness.editor.selection.slide = "s-1".to_owned();
    harness.idle_frame();
    crate::toolbar::insert_question(
        &mut harness.editor,
        coursecraft_course::QuestionKind::Matching,
    );
    harness.idle_frame();
    let new_slide_id = harness.editor.selection.slide.clone();
    let (prompt, first_pair_id, first_right) = {
        let q = harness
            .editor
            .session
            .course
            .slide(&new_slide_id)
            .and_then(|s| s.question.as_ref())
            .expect("inserted matching question");
        (
            q.prompt.clone(),
            q.pairs[0].id.clone(),
            q.pairs[0].right.clone(),
        )
    };
    harness.editor.open_preview_at(Some(&new_slide_id));
    let_transition_end(&mut harness);
    let chooses = preview_match_combo_centers(&harness);
    assert!(
        !chooses.is_empty(),
        "freshly inserted matching question must show Choose… controls in preview"
    );
    pick_matching_option_in_preview(&mut harness, chooses[0], &prompt, &first_right);
    let picked = harness
        .editor
        .preview
        .as_ref()
        .and_then(|p| p.state.as_ref())
        .and_then(|s| s.matches.get(&first_pair_id).cloned());
    assert_eq!(
        picked.as_deref(),
        Some(first_pair_id.as_str()),
        "freshly inserted matching question dropdown must select the clicked option"
    );
}

fn advance_and_settle_preview(h: &mut TestHarness) {
    for _ in 0..40 {
        h.advance_time(0.1);
        h.idle_frame();
    }
}

fn preview_slide_pt(h: &TestHarness, sx: f32, sy: f32) -> egui::Pos2 {
    h.editor
        .preview
        .as_ref()
        .and_then(|p| p.view.last_transform())
        .expect("preview transform")
        .to_screen_pos(pos2(sx, sy))
}

fn preview_current_slide(h: &TestHarness) -> String {
    let p = h.editor.preview.as_ref().expect("preview");
    let idx = p.state.as_ref().expect("state").slide;
    p.course
        .slides()
        .nth(idx)
        .map(|s| s.id.clone())
        .unwrap_or_default()
}

fn preview_has_layer(h: &TestHarness, layer: &str) -> bool {
    h.editor
        .preview
        .as_ref()
        .and_then(|p| p.state.as_ref())
        .is_some_and(|s| s.visible_layers.iter().any(|l| l == layer))
}

fn walk_feature_tour_stops(h: &mut TestHarness) {
    use coursecraft_course::Value;

    // Slide 1: tour (Welcome)
    advance_and_settle_preview(h);
    assert_eq!(preview_current_slide(h), "tour");
    h.click_at(preview_slide_pt(h, 188.0, 584.0));
    advance_and_settle_preview(h);
    assert_eq!(preview_current_slide(h), "media");

    // Player chrome drawer (Menu & Transcript) on media slide.
    let outline_rect = h
        .editor
        .preview
        .as_ref()
        .unwrap()
        .frame
        .chrome_rect(&coursecraft_render::ChromeButton::Outline)
        .expect("outline button");
    h.click_at(outline_rect.center());
    for _ in 0..10 {
        h.advance_time(0.05);
        h.idle_frame();
    }
    assert!(h.editor.preview.as_ref().unwrap().frame.drawer_open());
    assert!(h.find_text("Transcript").is_some());
    h.press(Key::Escape, Modifiers::NONE);
    for _ in 0..20 {
        h.advance_time(0.05);
        h.idle_frame();
    }
    assert!(!h.editor.preview.as_ref().unwrap().frame.drawer_open());

    // Slide 2: media (Video and sound)
    h.click_at(preview_slide_pt(h, 850.0, 474.0));
    h.idle_frame();
    assert!(h.editor.preview.as_ref().is_some_and(|p| {
        p.log
            .iter()
            .any(|l| l.contains("md-video") && l.contains("play"))
    }));
    h.click_at(preview_slide_pt(h, 1040.0, 474.0));
    h.idle_frame();
    assert!(h.editor.preview.as_ref().is_some_and(|p| {
        p.log
            .iter()
            .any(|l| l.contains("md-chime") && l.contains("play"))
    }));
    h.click_at(preview_slide_pt(h, 1102.0, 624.0));
    advance_and_settle_preview(h);
    assert_eq!(preview_current_slide(h), "interact");

    // Slide 3: interact (Layers, states, variables)
    for (cx, expected_layer, expected_count) in [
        (632.0, "about-layers", 1.0),
        (856.0, "about-states", 2.0),
        (1080.0, "about-variables", 3.0),
    ] {
        h.click_at(preview_slide_pt(h, cx, 262.0));
        h.advance_time(0.5);
        h.idle_frame();
        h.idle_frame();
        assert!(preview_has_layer(h, expected_layer));
        let explored = h
            .editor
            .preview
            .as_ref()
            .unwrap()
            .state
            .as_ref()
            .unwrap()
            .variables
            .get("explored")
            .cloned();
        assert_eq!(explored, Some(Value::Number(expected_count)));
    }
    let counter_state = h
        .editor
        .preview
        .as_ref()
        .unwrap()
        .state
        .as_ref()
        .unwrap()
        .object_states
        .get("interact")
        .and_then(|m| m.get("ia-counter"))
        .cloned();
    assert_eq!(counter_state.as_deref(), Some("done"));
    h.click_at(preview_slide_pt(h, 1102.0, 624.0));
    advance_and_settle_preview(h);
    assert_eq!(preview_current_slide(h), "motion");

    // Slide 4: motion (Entrances, paths, transitions)
    h.click_at(preview_slide_pt(h, 970.0, 472.0));
    h.idle_frame();
    assert!(
        h.editor
            .preview
            .as_ref()
            .unwrap()
            .state
            .as_ref()
            .unwrap()
            .running_paths
            .contains_key("mo-star")
    );
    h.click_at(preview_slide_pt(h, 1124.0, 472.0));
    advance_and_settle_preview(h);
    assert_eq!(preview_current_slide(h), "motion");
    h.click_at(preview_slide_pt(h, 1102.0, 624.0));
    advance_and_settle_preview(h);
    assert_eq!(preview_current_slide(h), "campus");

    // Slide 5: campus (Markers on a picture)
    for (id, mx, my, title) in [
        ("cp-m1", 176.0, 235.0, "Library"),
        ("cp-m2", 625.0, 247.0, "Cafe"),
        ("cp-m3", 183.0, 437.0, "Science lab"),
        ("cp-m4", 578.0, 429.0, "Park"),
    ] {
        h.click_at(preview_slide_pt(h, mx, my));
        h.idle_frame();
        assert_eq!(
            h.editor
                .preview
                .as_ref()
                .unwrap()
                .state
                .as_ref()
                .unwrap()
                .marker_open
                .as_deref(),
            Some(id)
        );
        assert!(h.find_text(title).is_some());
        h.click_at(preview_slide_pt(h, 20.0, 20.0));
        h.idle_frame();
        assert!(
            h.editor
                .preview
                .as_ref()
                .unwrap()
                .state
                .as_ref()
                .unwrap()
                .marker_open
                .is_none()
        );
    }
    h.click_at(preview_slide_pt(h, 1092.0, 624.0));
    advance_and_settle_preview(h);
    assert_eq!(preview_current_slide(h), "q-mc");
}

fn submit_and_continue_feature_tour_quiz(
    h: &mut TestHarness,
    layer: &str,
    button: &str,
    next: &str,
) {
    h.click_at(preview_slide_pt(h, 178.0, 612.0));
    advance_and_settle_preview(h);
    assert!(preview_has_layer(h, layer), "expected layer {layer}");
    let btn = h.find_text(button).expect("feedback button");
    h.click_at(btn);
    advance_and_settle_preview(h);
    assert_eq!(preview_current_slide(h), next);
}

fn walk_feature_tour_quiz_and_results(h: &mut TestHarness) {
    // Slide 6: q-mc (Multiple choice) — wrong attempt + Try again + correct attempt
    let mc_wrong = h.find_text("A new scene").expect("MC wrong choice");
    h.click_at(mc_wrong);
    h.idle_frame();
    submit_and_continue_feature_tour_quiz(h, "q-mc-incorrect", "Try again", "q-mc");
    let mc_a = h.find_text("A layer").expect("MC choice A layer");
    h.click_at(mc_a);
    h.idle_frame();
    submit_and_continue_feature_tour_quiz(h, "q-mc-correct", "Continue  →", "q-tf");

    // Slide 7: q-tf (True/False)
    let tf_true = h.find_text("True").expect("TF True");
    h.click_at(tf_true);
    h.idle_frame();
    submit_and_continue_feature_tour_quiz(h, "q-tf-correct", "Continue  →", "q-fill");

    // Slide 8: q-fill (Fill-in)
    let fill_pos = h
        .find_text("Type your answer")
        .expect("fill-in placeholder");
    h.click_at(fill_pos);
    h.idle_frame();
    h.frame(vec![egui::Event::Text("variable".to_owned())]);
    h.idle_frame();
    assert_eq!(
        h.editor
            .preview
            .as_ref()
            .unwrap()
            .state
            .as_ref()
            .unwrap()
            .text_entry,
        "variable"
    );
    submit_and_continue_feature_tour_quiz(h, "q-fill-correct", "Continue  →", "q-match");

    // Slide 9: q-match (Matching) — mouse dropdown interaction for all 3 pairs
    let match_prompt = "Match each feature to what it does.";
    let chooses = preview_match_combo_centers(h);
    assert_eq!(chooses.len(), 3, "q-match must show 3 Choose… dropdowns");
    pick_matching_option_in_preview(
        h,
        chooses[0],
        match_prompt,
        "Runs an action when something happens",
    );
    pick_matching_option_in_preview(h, chooses[1], match_prompt, "Changes how an object looks");
    pick_matching_option_in_preview(h, chooses[2], match_prompt, "Opens a pop-up on a picture");
    submit_and_continue_feature_tour_quiz(h, "q-match-correct", "Continue  →", "q-map");

    // Slide 10: q-map (Hotspot)
    h.click_at(preview_slide_pt(h, 230.0, 220.0));
    h.idle_frame();
    assert_eq!(
        h.editor
            .preview
            .as_ref()
            .unwrap()
            .state
            .as_ref()
            .unwrap()
            .hotspot_markers
            .len(),
        1
    );
    submit_and_continue_feature_tour_quiz(h, "q-map-correct", "Continue  →", "q-sort");

    // Slide 11: q-sort (Drag and drop)
    for (sx, sy, tx, ty) in [
        (184.0, 224.0, 288.0, 425.0),
        (392.0, 224.0, 288.0, 425.0),
        (600.0, 224.0, 708.0, 425.0),
        (808.0, 224.0, 708.0, 425.0),
    ] {
        let from = preview_slide_pt(h, sx, sy);
        let to = preview_slide_pt(h, tx, ty);
        h.drag_by(from, to - from, 4, Modifiers::NONE);
        h.idle_frame();
    }
    submit_and_continue_feature_tour_quiz(h, "q-sort-correct", "See result  →", "results");

    // Slide 12: results (6/6 = 100% -> passed)
    assert!(preview_has_layer(h, "passed"));
    assert!(
        h.find_text("100%").is_some(),
        "results slide must show 100% after answering all 6 questions correctly"
    );
    let finish = h.find_text("Finish  ✓").expect("results Finish");
    h.click_at(finish);
    h.idle_frame();
    assert!(h.editor.preview.as_ref().unwrap().ended);
}

#[test]
fn feature_tour_all_slides_and_interactions_in_preview() {
    let json = include_str!("../../../examples/feature-tour/course.json");
    let course = Course::from_json(json).expect("valid feature-tour course");
    let mut h = TestHarness::new_with_size(course, (1280.0, 800.0));
    h.editor.open_preview_at(None);
    walk_feature_tour_stops(&mut h);
    walk_feature_tour_quiz_and_results(&mut h);
}

fn two_slide_seek_course() -> Course {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m74-s2-preview-course",
        "title": "Two Slide Seek Course",
        "slide_size": { "w": 1280, "h": 720 },
        "player": {
            "show_seekbar": true,
            "show_menu": true
        },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [
                {
                    "id": "s1",
                    "title": "Slide 1",
                    "duration_ms": 5000,
                    "objects": [{
                        "id": "next-btn",
                        "name": "Next Button",
                        "kind": { "type": "button", "label": "Go Next" },
                        "frame": { "x": 100.0, "y": 100.0, "w": 160.0, "h": 50.0 }
                    }],
                    "triggers": [{
                        "when": { "event": "click", "object": "next-btn" },
                        "action": { "action": "jump_to_slide", "target": "next" }
                    }]
                },
                {
                    "id": "s2",
                    "title": "Slide 2",
                    "duration_ms": 9000,
                    "objects": [{
                        "id": "s2-txt",
                        "name": "S2 Text",
                        "kind": { "type": "text", "text": "Slide Two Body" },
                        "frame": { "x": 100.0, "y": 100.0, "w": 300.0, "h": 60.0 }
                    }]
                }
            ]
        }]
    })
    .to_string();
    Course::from_json(&json).expect("valid course")
}

#[test]
fn m74_s2_preview_next_slide_starts_seek_bar_at_zero_and_repaints() {
    let advance_to_mid_s1 = |h: &mut TestHarness, pause: bool| {
        h.editor.open_preview_at(None);
        for _ in 0..3 {
            h.idle_frame();
        }
        let preview = h.editor.preview.as_mut().expect("preview open");
        let state = preview.state.take().expect("state");
        let mut player = coursecraft_logic::Player::resume(&preview.course, state).expect("player");
        player.handle(&coursecraft_logic::Input::Tick { ms: 2500 });
        if pause {
            player.handle(&coursecraft_logic::Input::PlayerPause);
        }
        preview.state = Some(player.into_state());
        h.idle_frame();
    };

    // 1. Control strip Next button while playing
    {
        let mut h = TestHarness::new_with_size(two_slide_seek_course(), (1280.0, 800.0));
        advance_to_mid_s1(&mut h, false);
        let next_rect = h
            .editor
            .preview
            .as_ref()
            .expect("preview")
            .frame
            .chrome_rect(&coursecraft_render::ChromeButton::Next)
            .expect("strip Next button rect");
        h.click_at(next_rect.center());
        assert!(
            h.ctx.requested_repaint_last_pass(),
            "clicking Next in preview must request an immediate repaint"
        );
        h.idle_frame();
        let preview = h.editor.preview.as_ref().expect("preview");
        let player =
            coursecraft_logic::Player::resume(&preview.course, preview.state.clone().unwrap())
                .expect("player");
        assert_eq!(player.current_slide().map(|s| s.id.as_str()), Some("s2"));
        assert!(
            player.seek_info().elapsed_ms < 100,
            "expected elapsed_ms < 100, got {}",
            player.seek_info().elapsed_ms
        );
        assert!(
            h.find_text("0:00 / 0:09").is_some(),
            "preview strip must show 0:00 / 0:09 on slide 2"
        );
    }

    // 2. Control strip Next button while paused
    {
        let mut h = TestHarness::new_with_size(two_slide_seek_course(), (1280.0, 800.0));
        advance_to_mid_s1(&mut h, true);
        let next_rect = h
            .editor
            .preview
            .as_ref()
            .expect("preview")
            .frame
            .chrome_rect(&coursecraft_render::ChromeButton::Next)
            .expect("strip Next button rect");
        h.click_at(next_rect.center());
        assert!(
            h.ctx.requested_repaint_last_pass(),
            "clicking Next while paused must still request an immediate repaint"
        );
        h.idle_frame();
        let preview = h.editor.preview.as_ref().expect("preview");
        let player =
            coursecraft_logic::Player::resume(&preview.course, preview.state.clone().unwrap())
                .expect("player");
        assert_eq!(player.current_slide().map(|s| s.id.as_str()), Some("s2"));
        assert!(player.seek_info().elapsed_ms < 100);
        assert!(h.find_text("0:00 / 0:09").is_some());
    }

    // 3. On-slide Next button trigger
    {
        let mut h = TestHarness::new_with_size(two_slide_seek_course(), (1280.0, 800.0));
        advance_to_mid_s1(&mut h, false);
        let btn = preview_slide_pt(&h, 180.0, 125.0);
        h.click_at(btn);
        assert!(h.ctx.requested_repaint_last_pass());
        h.idle_frame();
        let preview = h.editor.preview.as_ref().expect("preview");
        let player =
            coursecraft_logic::Player::resume(&preview.course, preview.state.clone().unwrap())
                .expect("player");
        assert_eq!(player.current_slide().map(|s| s.id.as_str()), Some("s2"));
        assert!(player.seek_info().elapsed_ms < 100);
        assert!(h.find_text("0:00 / 0:09").is_some());
    }

    // 4. Outline menu item
    {
        let mut h = TestHarness::new_with_size(two_slide_seek_course(), (1280.0, 800.0));
        advance_to_mid_s1(&mut h, false);
        if h.editor
            .preview
            .as_ref()
            .expect("preview")
            .frame
            .drawer_rect()
            .is_none()
        {
            let outline_rect = h
                .editor
                .preview
                .as_ref()
                .expect("preview")
                .frame
                .chrome_rect(&coursecraft_render::ChromeButton::Outline)
                .expect("strip Outline button rect");
            h.click_at(outline_rect.center());
            for _ in 0..20 {
                h.idle_frame();
            }
        }
        let s2_row = h
            .editor
            .preview
            .as_ref()
            .expect("preview")
            .frame
            .chrome_rect(&coursecraft_render::ChromeButton::DrawerRow("s2".into()))
            .expect("Slide 2 in outline");
        h.click_at(s2_row.center());
        assert!(h.ctx.requested_repaint_last_pass());
        h.idle_frame();
        let preview = h.editor.preview.as_ref().expect("preview");
        let player =
            coursecraft_logic::Player::resume(&preview.course, preview.state.clone().unwrap())
                .expect("player");
        assert_eq!(player.current_slide().map(|s| s.id.as_str()), Some("s2"));
        assert!(player.seek_info().elapsed_ms < 100);
        assert!(h.find_text("0:00 / 0:09").is_some());
    }

    // 5. Keyboard Right arrow
    {
        let mut h = TestHarness::new_with_size(two_slide_seek_course(), (1280.0, 800.0));
        advance_to_mid_s1(&mut h, false);
        h.press(Key::ArrowRight, Modifiers::NONE);
        assert!(h.ctx.requested_repaint_last_pass());
        h.idle_frame();
        let preview = h.editor.preview.as_ref().expect("preview");
        let player =
            coursecraft_logic::Player::resume(&preview.course, preview.state.clone().unwrap())
                .expect("player");
        assert_eq!(player.current_slide().map(|s| s.id.as_str()), Some("s2"));
        assert!(player.seek_info().elapsed_ms < 100);
        assert!(h.find_text("0:00 / 0:09").is_some());
    }
}

#[test]
fn m74_s2_editor_timeline_resets_playhead_on_slide_switch() {
    let mut h = TestHarness::new(two_slide_seek_course());
    h.idle_frame();
    h.idle_frame();

    // Start timeline playback on slide 1 and advance playhead > 0.
    h.editor.toggle_timeline_playback(5000);
    for _ in 0..5 {
        h.idle_frame();
    }
    assert!(h.editor.timeline_playback.is_playing());
    assert!(
        h.editor.ui.timeline.playhead_ms > 0,
        "expected playhead_ms > 0 while playing slide 1"
    );

    // Switch to Slide 2 while playing.
    let s2_row = h
        .find_text_in("Slide 2", h.left_panel_rect())
        .expect("Slide 2 in left panel");
    h.click_at(s2_row);
    h.idle_frame();

    assert!(!h.editor.timeline_playback.is_playing());
    assert_eq!(
        h.editor.ui.timeline.playhead_ms, 0,
        "switching slides in the editor must reset timeline playhead_ms to 0"
    );
}

#[test]
fn m74_s2_editor_timeline_scrubbed_slide_switch_resets_and_repaints_immediately() {
    let mut h = TestHarness::new(two_slide_seek_course());
    h.idle_frame();
    h.idle_frame();

    // Scrub slide 1 while paused (not playing).
    h.editor.ui.timeline.playhead_ms = 2500;
    h.idle_frame();
    assert!(!h.editor.timeline_playback.is_playing());
    assert_eq!(h.editor.ui.timeline.playhead_ms, 2500);

    // Click Slide 2 in the left panel: playhead resets on the same frame and requests a repaint
    // so the timeline panel (drawn before the slide list) updates without waiting for another event.
    let s2_row = h
        .find_text_in("Slide 2", h.left_panel_rect())
        .expect("Slide 2 in left panel");
    h.click_at(s2_row);
    assert_eq!(
        h.editor.ui.timeline.playhead_ms, 0,
        "clicking Slide 2 must reset scrubbed playhead_ms immediately"
    );
    assert!(
        h.ctx.requested_repaint_last_pass(),
        "clicking Slide 2 must request an immediate repaint so the timeline refreshes"
    );
    h.idle_frame();
    assert_eq!(h.editor.ui.timeline.playhead_ms, 0);
}

#[test]
fn m76_s5_preview_fullscreen_toggle_emits_viewport_command() {
    let mut harness = TestHarness::new_with_size(test_course(), (1280.0, 800.0));
    open_preview(&mut harness);

    // Enter full screen via F11.
    harness.frame(vec![egui::Event::Key {
        key: Key::F11,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);
    assert!(
        harness
            .last_viewport_commands
            .contains(&egui::ViewportCommand::Fullscreen(true)),
        "F11 must emit ViewportCommand::Fullscreen(true)"
    );
    assert!(
        harness
            .editor
            .preview
            .as_ref()
            .is_some_and(|p| p.fullscreen)
    );
    harness.frame(vec![egui::Event::Key {
        key: Key::F11,
        physical_key: None,
        pressed: false,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);

    // Exit full screen via Escape.
    harness.frame(vec![egui::Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);
    assert!(
        harness
            .last_viewport_commands
            .contains(&egui::ViewportCommand::Fullscreen(false)),
        "Escape from fullscreen must emit ViewportCommand::Fullscreen(false)"
    );
    assert!(
        !harness
            .editor
            .preview
            .as_ref()
            .is_some_and(|p| p.fullscreen)
    );
    harness.frame(vec![egui::Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed: false,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);

    // Toggle full screen via the player strip button.
    let fs_rect = harness
        .editor
        .preview
        .as_ref()
        .expect("preview")
        .frame
        .chrome_rect(&coursecraft_render::ChromeButton::Fullscreen)
        .expect("player strip fullscreen button");
    harness.click_at(fs_rect.center());
    assert!(
        harness
            .last_viewport_commands
            .contains(&egui::ViewportCommand::Fullscreen(true)),
        "player strip fullscreen button must emit ViewportCommand::Fullscreen(true)"
    );
    assert!(
        harness
            .editor
            .preview
            .as_ref()
            .is_some_and(|p| p.fullscreen)
    );
    harness.idle_frame();

    let fs_rect2 = harness
        .editor
        .preview
        .as_ref()
        .expect("preview")
        .frame
        .chrome_rect(&coursecraft_render::ChromeButton::Fullscreen)
        .expect("player strip fullscreen button");
    harness.click_at(fs_rect2.center());
    assert!(
        harness
            .last_viewport_commands
            .contains(&egui::ViewportCommand::Fullscreen(false)),
        "player strip fullscreen button again must emit ViewportCommand::Fullscreen(false)"
    );
    assert!(
        !harness
            .editor
            .preview
            .as_ref()
            .is_some_and(|p| p.fullscreen)
    );
}

#[test]
fn m76_s5_closing_fullscreen_preview_restores_window_state() {
    let mut harness = TestHarness::new_with_size(test_course(), (1280.0, 800.0));
    open_preview(&mut harness);

    harness.frame(vec![egui::Event::Key {
        key: Key::F11,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);
    assert!(
        harness
            .last_viewport_commands
            .contains(&egui::ViewportCommand::Fullscreen(true))
    );
    harness.frame(vec![egui::Event::Key {
        key: Key::F11,
        physical_key: None,
        pressed: false,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);

    let close_btn = harness
        .find_icon(coursecraft_render::Icon::X)
        .expect("Close preview button");
    harness.click_at(close_btn);
    assert!(harness.editor.preview.is_none());
    assert!(
        harness
            .last_viewport_commands
            .contains(&egui::ViewportCommand::Fullscreen(false)),
        "closing fullscreen preview must emit ViewportCommand::Fullscreen(false)"
    );
}

#[test]
fn m76_s5_preview_keeps_already_fullscreen_window_on_close() {
    let mut harness = TestHarness::new_with_size(test_course(), (1280.0, 800.0));
    harness.viewport_fullscreen = Some(true);
    open_preview(&mut harness);

    harness.frame(vec![egui::Event::Key {
        key: Key::F11,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);
    assert!(
        !harness
            .last_viewport_commands
            .contains(&egui::ViewportCommand::Fullscreen(true))
            && !harness
                .last_viewport_commands
                .contains(&egui::ViewportCommand::Fullscreen(false))
    );
    assert!(
        harness
            .editor
            .preview
            .as_ref()
            .is_some_and(|p| p.fullscreen)
    );
    harness.frame(vec![egui::Event::Key {
        key: Key::F11,
        physical_key: None,
        pressed: false,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);

    harness.frame(vec![egui::Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);
    assert!(
        !harness
            .last_viewport_commands
            .contains(&egui::ViewportCommand::Fullscreen(false))
    );
    assert!(
        !harness
            .editor
            .preview
            .as_ref()
            .is_some_and(|p| p.fullscreen)
    );
    harness.frame(vec![egui::Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed: false,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);

    // Re-enter fullscreen and close directly while still fullscreen so the !open restore path is exercised.
    harness.frame(vec![egui::Event::Key {
        key: Key::F11,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);
    harness.frame(vec![egui::Event::Key {
        key: Key::F11,
        physical_key: None,
        pressed: false,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);
    assert!(
        harness
            .editor
            .preview
            .as_ref()
            .is_some_and(|p| p.fullscreen)
    );

    let close_btn = harness
        .find_icon(coursecraft_render::Icon::X)
        .expect("Close preview button");
    harness.click_at(close_btn);
    assert!(harness.editor.preview.is_none());
    assert!(
        !harness
            .last_viewport_commands
            .contains(&egui::ViewportCommand::Fullscreen(false)),
        "closing preview must never emit Fullscreen(false) when window was already fullscreen"
    );
}

#[test]
fn m76_s5_dropping_fullscreen_preview_restores_window_state() {
    let mut harness = TestHarness::new_with_size(test_course(), (1280.0, 800.0));
    open_preview(&mut harness);

    harness.frame(vec![egui::Event::Key {
        key: Key::F11,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);
    assert!(
        harness
            .last_viewport_commands
            .contains(&egui::ViewportCommand::Fullscreen(true))
    );
    harness.frame(vec![egui::Event::Key {
        key: Key::F11,
        physical_key: None,
        pressed: false,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);

    // Simulate external preview teardown (e.g. replace_course dropping Preview).
    harness.editor.replace_course(test_course());
    assert!(harness.editor.preview.is_none());
    harness.idle_frame();
    assert!(
        harness
            .last_viewport_commands
            .contains(&egui::ViewportCommand::Fullscreen(false)),
        "dropping a fullscreen preview externally must restore OS window fullscreen"
    );
}

fn run_frame_repaint_delay(
    harness: &mut TestHarness,
    events: Vec<egui::Event>,
) -> std::time::Duration {
    let raw_input = harness.next_raw_input(events);
    let output = harness.ctx.run_ui(raw_input, |ui| {
        let _ = harness.editor.show(ui);
    });
    let delay = output
        .viewport_output
        .get(&harness.ctx.viewport_id())
        .map_or(std::time::Duration::MAX, |vp| vp.repaint_delay);
    output.drop_without_applying_deltas();
    delay
}

fn click_at_repaint_delay(harness: &mut TestHarness, pos: egui::Pos2) -> std::time::Duration {
    harness.frame(vec![egui::Event::PointerMoved(pos)]);
    harness.frame(vec![egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    }]);
    run_frame_repaint_delay(
        harness,
        vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        }],
    )
}

#[test]
fn m90_t3_preview_skips_editor_body_and_repaints_on_close() {
    let mut harness = TestHarness::new_with_size(test_course(), (1280.0, 800.0));
    harness.idle_frame();
    assert!(
        harness.find_text("Triggers").is_some(),
        "editor panels should be painted before Preview opens"
    );

    open_preview(&mut harness);
    assert!(
        harness.find_text("Triggers").is_none(),
        "editor panels should not be painted while Preview is open"
    );
    assert!(
        harness.find_text("Score: %score%").is_none(),
        "editor canvas should not be painted while Preview is open"
    );

    let shapes = harness.frame_shapes(Vec::new());
    let backdrop_rect = shapes
        .iter()
        .find_map(|clipped| find_rect_with_fill(&clipped.shape, PREVIEW_BACKDROP_COLOR));
    assert!(
        backdrop_rect.is_some(),
        "Preview backdrop must still paint while editor body is skipped"
    );
    assert!(
        harness.find_text("Score: 42").is_some(),
        "Preview slide content must still paint while editor body is skipped"
    );

    // Let the preview slide timeline finish and settle so Preview is idle before closing;
    // that way the close-frame repaint assertion proves Editor::show requested it.
    if let Some(preview) = harness.editor.preview.as_mut() {
        preview.frame.reduced_motion = true;
    }
    for _ in 0..8 {
        harness.advance_time(1.0);
        let _ = harness.idle_frame();
    }
    let settled_delay = run_frame_repaint_delay(&mut harness, Vec::new());
    assert_eq!(
        settled_delay,
        std::time::Duration::MAX,
        "Preview must be quiet before testing close repaint, got {settled_delay:?}"
    );

    let close_btn = harness
        .find_icon(coursecraft_render::Icon::X)
        .expect("Close preview button");
    let close_delay = click_at_repaint_delay(&mut harness, close_btn);
    assert!(harness.editor.preview.is_none());
    assert_eq!(
        close_delay,
        std::time::Duration::ZERO,
        "closing Preview must request an immediate repaint so the editor body redraws"
    );

    harness.idle_frame();
    assert!(
        harness.find_text("Triggers").is_some(),
        "editor panels must repaint cleanly after Preview closes"
    );
}

#[test]
fn m90_t3_opening_preview_from_toolbar_button_requests_immediate_repaint() {
    let mut harness = TestHarness::new_with_size(test_course(), (1280.0, 800.0));
    for _ in 0..6 {
        harness.idle_frame();
    }
    // Wait for any deferred audit/layout frames to settle so the editor is quiet.
    let quiet_delay = run_frame_repaint_delay(&mut harness, Vec::new());
    assert_eq!(
        quiet_delay,
        std::time::Duration::MAX,
        "editor should be quiet before clicking Preview, got {quiet_delay:?}"
    );

    // Pick the toolbar Preview button (below the top menu bar).
    let preview_btn = harness
        .find_texts("Preview")
        .into_iter()
        .max_by(|a, b| a.y.total_cmp(&b.y))
        .expect("toolbar Preview button");
    let open_delay = click_at_repaint_delay(&mut harness, preview_btn);
    assert!(
        harness.editor.preview.is_some(),
        "clicking the toolbar Preview button must open Preview"
    );
    assert!(
        harness
            .editor
            .preview
            .as_ref()
            .and_then(|p| p.window_rect)
            .is_none(),
        "Preview has not drawn yet on the mid-frame click frame"
    );
    assert_eq!(
        open_delay,
        std::time::Duration::ZERO,
        "opening Preview mid-frame must request an immediate repaint so Preview draws on the next frame"
    );

    // Next frame enters the early Preview path: skips the editor body and lays out Preview.
    assert!(
        harness.find_text("Triggers").is_none(),
        "editor panels must be skipped on the next frame once Preview is open"
    );
    assert!(
        harness
            .editor
            .preview
            .as_ref()
            .and_then(|p| p.window_rect)
            .is_some(),
        "Preview must draw on the immediate next frame"
    );
    assert!(
        harness.find_text("Score: 42").is_some(),
        "Preview slide content must paint once Preview finishes its initial Area layout pass"
    );
}

fn m92b_hover_drift_course() -> Course {
    let json = r##"{
        "schema_version": 1,
        "id": "m92b-hover-drift",
        "title": "M92b Hover Drift Parity",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [
            {
                "id": "sc-1",
                "title": "Main",
                "slides": [
                    {
                        "id": "s-1",
                        "title": "Slide 1",
                        "duration_ms": 100,
                        "objects": [
                            {
                                "id": "box_stay",
                                "kind": { "type": "shape", "shape": "rectangle", "fill": "#3B82F6" },
                                "frame": { "x": 100.0, "y": 100.0, "w": 120.0, "h": 80.0 },
                                "motion_paths": [
                                    {
                                        "id": "p_stay",
                                        "points": [{ "x": 0.0, "y": 0.0 }, { "x": 120.0, "y": 0.0 }],
                                        "duration_ms": 400,
                                        "easing": "linear",
                                        "relative": true,
                                        "restart": "stay"
                                    }
                                ]
                            },
                            {
                                "id": "box_start_over",
                                "kind": { "type": "shape", "shape": "rectangle", "fill": "#10B981" },
                                "frame": { "x": 100.0, "y": 240.0, "w": 120.0, "h": 80.0 },
                                "motion_paths": [
                                    {
                                        "id": "p_start_over",
                                        "points": [{ "x": 0.0, "y": 0.0 }, { "x": 120.0, "y": 0.0 }],
                                        "duration_ms": 400,
                                        "easing": "linear",
                                        "relative": true,
                                        "restart": "start_over"
                                    }
                                ]
                            },
                            {
                                "id": "box_stay_no_return",
                                "kind": { "type": "shape", "shape": "rectangle", "fill": "#F59E0B" },
                                "frame": { "x": 100.0, "y": 380.0, "w": 120.0, "h": 80.0 },
                                "motion_paths": [
                                    {
                                        "id": "p_stay_only",
                                        "points": [{ "x": 0.0, "y": 0.0 }, { "x": 120.0, "y": 0.0 }],
                                        "duration_ms": 400,
                                        "easing": "linear",
                                        "relative": true,
                                        "restart": "stay"
                                    }
                                ]
                            }
                        ],
                        "triggers": [
                            {
                                "when": { "event": "hover_start", "object": "box_stay" },
                                "action": { "action": "move_on_path", "object": "box_stay", "path": "p_stay" }
                            },
                            {
                                "when": { "event": "hover_end", "object": "box_stay" },
                                "action": { "action": "move_to_start", "object": "box_stay", "duration_ms": 300, "easing": "linear" }
                            },
                            {
                                "when": { "event": "hover_start", "object": "box_start_over" },
                                "action": { "action": "move_on_path", "object": "box_start_over", "path": "p_start_over" }
                            },
                            {
                                "when": { "event": "hover_end", "object": "box_start_over" },
                                "action": { "action": "move_to_start", "object": "box_start_over", "duration_ms": 0, "easing": "linear" }
                            },
                            {
                                "when": { "event": "hover_start", "object": "box_stay_no_return" },
                                "action": { "action": "move_on_path", "object": "box_stay_no_return", "path": "p_stay_only" }
                            }
                        ]
                    }
                ]
            }
        ]
    }"##;
    Course::from_json(json).expect("valid m92b hover drift course")
}

fn assert_preview_pose(
    preview: &crate::preview::Preview,
    object_id: &str,
    base_xy: (f32, f32),
    expected_offset: (f32, f32),
) {
    let state = preview.state.as_ref().expect("preview state").clone();
    let player = coursecraft_logic::Player::resume(&preview.course, state).expect("resume player");
    let sample = player.sample_object(object_id).expect("sample_object");
    assert!(
        (sample.offset.0 - expected_offset.0).abs() < 0.05
            && (sample.offset.1 - expected_offset.1).abs() < 0.05,
        "{object_id}: expected offset {expected_offset:?}, got {:?}",
        sample.offset
    );
    assert!(
        sample.rotation_deg.abs() < 0.05,
        "{object_id}: expected 0 rotation, got {}",
        sample.rotation_deg
    );

    let items = coursecraft_render::compose(&player);
    let item = items
        .iter()
        .find(|i| i.hit == coursecraft_render::Hit::Object(object_id.to_owned()))
        .expect("composed item");
    assert!(
        (item.rect.min.x - (base_xy.0 + sample.offset.0)).abs() < 0.05
            && (item.rect.min.y - (base_xy.1 + sample.offset.1)).abs() < 0.05,
        "{object_id}: composed rect {:?} disagrees with sample offset {:?}",
        item.rect,
        sample.offset
    );
    assert!(
        (item.rotation - sample.rotation_deg).abs() < 0.05,
        "{object_id}: composed rotation {} disagrees with sample {}",
        item.rotation,
        sample.rotation_deg
    );
}

#[test]
fn m92b_t2_preview_hover_path_and_move_to_start_never_drifts() {
    use coursecraft_logic::Input;

    let mut harness = TestHarness::new_with_size(m92b_hover_drift_course(), (1280.0, 800.0));
    open_preview(&mut harness);
    let preview = harness.editor.preview.as_mut().expect("preview open");
    let _ = preview.handle(&Input::Tick { ms: 100 }, None);

    // 10 rapid hover-in / tick (partial and full) / hover-out / tick cycles on stay + move_to_start.
    for cycle in 0..10 {
        let _ = preview.handle(
            &Input::HoverStart {
                object: "box_stay".to_owned(),
            },
            None,
        );
        if cycle % 2 == 0 {
            // Partial hover-in (200/400 ms -> +60px), then hover-out mid-trip.
            let _ = preview.handle(&Input::Tick { ms: 200 }, None);
            assert_preview_pose(preview, "box_stay", (100.0, 100.0), (60.0, 0.0));
            let _ = preview.handle(
                &Input::HoverEnd {
                    object: "box_stay".to_owned(),
                },
                None,
            );
            // Mid-return (150/300 ms from +60px -> +30px).
            let _ = preview.handle(&Input::Tick { ms: 150 }, None);
            assert_preview_pose(preview, "box_stay", (100.0, 100.0), (30.0, 0.0));
            let _ = preview.handle(&Input::Tick { ms: 150 }, None);
            assert_preview_pose(preview, "box_stay", (100.0, 100.0), (0.0, 0.0));
        } else {
            // Full hover-in (400 ms -> +120px), then hover-out and full return.
            let _ = preview.handle(&Input::Tick { ms: 400 }, None);
            assert_preview_pose(preview, "box_stay", (100.0, 100.0), (120.0, 0.0));
            let _ = preview.handle(
                &Input::HoverEnd {
                    object: "box_stay".to_owned(),
                },
                None,
            );
            let _ = preview.handle(&Input::Tick { ms: 150 }, None);
            assert_preview_pose(preview, "box_stay", (100.0, 100.0), (60.0, 0.0));
            let _ = preview.handle(&Input::Tick { ms: 150 }, None);
            assert_preview_pose(preview, "box_stay", (100.0, 100.0), (0.0, 0.0));
        }
    }

    // Re-hovering mid-return restarts from home rather than drifting.
    let _ = preview.handle(
        &Input::HoverStart {
            object: "box_stay".to_owned(),
        },
        None,
    );
    let _ = preview.handle(&Input::Tick { ms: 400 }, None);
    assert_preview_pose(preview, "box_stay", (100.0, 100.0), (120.0, 0.0));
    let _ = preview.handle(
        &Input::HoverEnd {
            object: "box_stay".to_owned(),
        },
        None,
    );
    let _ = preview.handle(&Input::Tick { ms: 150 }, None);
    assert_preview_pose(preview, "box_stay", (100.0, 100.0), (60.0, 0.0));
    let _ = preview.handle(
        &Input::HoverStart {
            object: "box_stay".to_owned(),
        },
        None,
    );
    let _ = preview.handle(&Input::Tick { ms: 200 }, None);
    assert_preview_pose(preview, "box_stay", (100.0, 100.0), (60.0, 0.0));
    let _ = preview.handle(&Input::Tick { ms: 200 }, None);
    assert_preview_pose(preview, "box_stay", (100.0, 100.0), (120.0, 0.0));
    let _ = preview.handle(
        &Input::HoverEnd {
            object: "box_stay".to_owned(),
        },
        None,
    );
    let _ = preview.handle(&Input::Tick { ms: 300 }, None);
    assert_preview_pose(preview, "box_stay", (100.0, 100.0), (0.0, 0.0));

    // start_over restarts from home mid-trip, and 0 ms move_to_start jumps immediately.
    let _ = preview.handle(
        &Input::HoverStart {
            object: "box_start_over".to_owned(),
        },
        None,
    );
    let _ = preview.handle(&Input::Tick { ms: 200 }, None);
    assert_preview_pose(preview, "box_start_over", (100.0, 240.0), (60.0, 0.0));
    let _ = preview.handle(
        &Input::HoverStart {
            object: "box_start_over".to_owned(),
        },
        None,
    );
    let _ = preview.handle(&Input::Tick { ms: 200 }, None);
    assert_preview_pose(preview, "box_start_over", (100.0, 240.0), (60.0, 0.0));
    let _ = preview.handle(&Input::Tick { ms: 200 }, None);
    assert_preview_pose(preview, "box_start_over", (100.0, 240.0), (120.0, 0.0));
    let _ = preview.handle(
        &Input::HoverEnd {
            object: "box_start_over".to_owned(),
        },
        None,
    );
    assert_preview_pose(preview, "box_start_over", (100.0, 240.0), (0.0, 0.0));

    // Stay path without move_to_start: repeated hovers after completion stay at (120, 0) with zero drift.
    let _ = preview.handle(
        &Input::HoverStart {
            object: "box_stay_no_return".to_owned(),
        },
        None,
    );
    let _ = preview.handle(&Input::Tick { ms: 400 }, None);
    assert_preview_pose(preview, "box_stay_no_return", (100.0, 380.0), (120.0, 0.0));
    for _ in 0..5 {
        let _ = preview.handle(
            &Input::HoverEnd {
                object: "box_stay_no_return".to_owned(),
            },
            None,
        );
        let _ = preview.handle(
            &Input::HoverStart {
                object: "box_stay_no_return".to_owned(),
            },
            None,
        );
        let _ = preview.handle(&Input::Tick { ms: 200 }, None);
        assert_preview_pose(preview, "box_stay_no_return", (100.0, 380.0), (120.0, 0.0));
    }
}
