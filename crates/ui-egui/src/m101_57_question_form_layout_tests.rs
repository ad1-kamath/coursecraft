//! M101 (#57): Question Form View fields use available width and buttons never wrap.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::test_harness::TestHarness;
use coursecraft_engine::Session;
use serde_json::json;

fn form_harness(kind: &str, size: (f32, f32)) -> TestHarness {
    let mut s = Session::blank("FormLayout");
    s.execute(
        "question.insert",
        &json!({ "slide": "slide1", "kind": kind }),
    )
    .expect("question.insert");
    let mut h = TestHarness::new_with_size(s.course.clone(), size);
    h.editor.ui.ribbon.visible = true;
    h.editor.selection.slide = "slide1".into();
    h.editor.ui.question_form_view = true;
    h.idle_frame();
    h.idle_frame();
    h
}

fn choice_width_and_right(kind: &str, size: (f32, f32)) -> (f32, f32, f32) {
    let h = form_harness(kind, size);
    let prompt = h
        .editor
        .ui
        .question_form
        .prompt_rect
        .expect("prompt_rect drawn");
    let rects = &h.editor.ui.question_form.choice_text_rects;
    assert!(!rects.is_empty(), "choice text rects should be populated");
    let min_w = rects
        .iter()
        .map(|r| r.width())
        .fold(f32::INFINITY, f32::min);
    let max_right = rects
        .iter()
        .map(|r| r.max.x)
        .fold(f32::NEG_INFINITY, f32::max);
    (min_w, max_right, prompt.max.x)
}

#[test]
fn m101_57_choice_fields_take_available_width_across_resolutions() {
    let (w_1280, right_1280, edge_1280) =
        choice_width_and_right("multiple_choice", (1280.0, 720.0));
    let (w_1366, right_1366, edge_1366) =
        choice_width_and_right("multiple_choice", (1366.0, 768.0));
    let (w_1536, right_1536, edge_1536) =
        choice_width_and_right("multiple_choice", (1536.0, 864.0));

    assert!(
        w_1280 >= 260.0,
        "choice text width at 1280x720 should be >= 260.0, got {w_1280:.1}"
    );
    assert!(
        w_1366 > w_1280,
        "choice text width should grow from 1280x720 ({w_1280:.1}) to 1366x768 ({w_1366:.1})"
    );
    assert!(
        w_1536 > w_1366,
        "choice text width should grow from 1366x768 ({w_1366:.1}) to 1536x864 ({w_1536:.1})"
    );
    assert!(
        right_1280 <= edge_1280 + 2.0,
        "choice field clips right edge at 1280x720: {right_1280:.1} > {edge_1280:.1}"
    );
    assert!(
        right_1366 <= edge_1366 + 2.0,
        "choice field clips right edge at 1366x768: {right_1366:.1} > {edge_1366:.1}"
    );
    assert!(
        right_1536 <= edge_1536 + 2.0,
        "choice field clips right edge at 1536x864: {right_1536:.1} > {edge_1536:.1}"
    );

    // ByChoice feedback + PerAnswer points at 1280x720 keeps choice fields >= 180 px without clipping.
    let mut s = Session::blank("FormLayoutAllCols");
    s.execute(
        "question.insert",
        &json!({ "slide": "slide1", "kind": "multiple_choice" }),
    )
    .expect("question.insert");
    s.execute(
        "question.set_feedback_mode",
        &json!({ "slide": "slide1", "mode": "by_choice" }),
    )
    .expect("set_feedback_mode");
    let mut q = s.course.slide("slide1").unwrap().question.clone().unwrap();
    q.set_scoring(coursecraft_course::Scoring::PerAnswer);
    s.execute("question.set", &json!({ "slide": "slide1", "question": q }))
        .expect("question.set");

    let mut h = TestHarness::new_with_size(s.course.clone(), (1280.0, 720.0));
    h.editor.ui.ribbon.visible = true;
    h.editor.selection.slide = "slide1".into();
    h.editor.ui.question_form_view = true;
    h.idle_frame();
    h.idle_frame();

    let form = &h.editor.ui.question_form;
    let edge = form.prompt_rect.expect("prompt_rect").max.x;
    assert!(!form.choice_text_rects.is_empty());
    for (i, r) in form.choice_text_rects.iter().enumerate() {
        assert!(
            r.width() >= 180.0,
            "choice {i} with all columns at 1280x720 too narrow: {:.1}",
            r.width()
        );
    }
    for (i, r) in form.choice_points_rects.iter().enumerate() {
        assert!(
            r.max.x <= edge + 2.0,
            "points {i} clips right edge at 1280x720: {:.1} > {edge:.1}",
            r.max.x
        );
    }
}

#[test]
fn m101_57_buttons_never_wrap_at_all_resolutions_and_long_translations() {
    for (size, pseudo) in [
        ((1280.0, 720.0), false),
        ((1366.0, 768.0), false),
        ((1536.0, 864.0), false),
        ((1280.0, 720.0), true),
        ((1366.0, 768.0), true),
        ((1536.0, 864.0), true),
    ] {
        let mut h = form_harness("multiple_choice", size);
        if pseudo {
            h.editor.set_language("pseudo");
            h.idle_frame();
            h.idle_frame();
        }
        let form = &h.editor.ui.question_form;
        let edge = form.prompt_rect.expect("prompt_rect").max.x;
        let tag = format!("{}x{} pseudo={pseudo}", size.0, size.1);

        let media_menu = form.media_menu_rect.expect("media_menu_rect");
        assert!(
            media_menu.height() <= 34.0,
            "{tag}: Media menu wrapped, height={:.1}",
            media_menu.height()
        );
        assert!(
            media_menu.max.x <= edge + 2.0,
            "{tag}: Media menu clipped right edge: {:.1} > {edge:.1}",
            media_menu.max.x
        );

        let audio_menu = form.audio_menu_rect.expect("audio_menu_rect");
        assert!(
            audio_menu.height() <= 34.0,
            "{tag}: Audio menu wrapped, height={:.1}",
            audio_menu.height()
        );
        assert!(
            audio_menu.max.x <= edge + 2.0,
            "{tag}: Audio menu clipped right edge: {:.1} > {edge:.1}",
            audio_menu.max.x
        );

        assert!(
            !form.feedback_media_menu_rects.is_empty(),
            "{tag}: expected feedback Add buttons"
        );
        for (i, r) in form.feedback_media_menu_rects.iter().enumerate() {
            assert!(
                r.height() <= 34.0,
                "{tag}: feedback Add button {i} wrapped, height={:.1}",
                r.height()
            );
            assert!(
                r.max.x <= edge + 2.0,
                "{tag}: feedback Add button {i} clipped right edge: {:.1} > {edge:.1}",
                r.max.x
            );
        }

        assert!(
            !form.choice_picture_add_rects.is_empty(),
            "{tag}: expected Add picture buttons"
        );
        for (i, r) in form.choice_picture_add_rects.iter().enumerate() {
            assert!(
                r.height() <= 34.0,
                "{tag}: Add picture button {i} wrapped, height={:.1}",
                r.height()
            );
            assert!(
                r.max.x <= edge + 2.0,
                "{tag}: Add picture button {i} clipped right edge: {:.1} > {edge:.1}",
                r.max.x
            );
        }
    }
}

#[test]
fn m101_57_attached_media_alt_and_other_question_kinds_use_available_width() {
    // 1. Attached choice picture and feedback picture alt text fields stay >= 120 px.
    let mut s = Session::blank("AttachedMedia");
    s.execute(
        "question.insert",
        &json!({ "slide": "slide1", "kind": "multiple_choice" }),
    )
    .expect("question.insert");
    let choice_id = s
        .course
        .slide("slide1")
        .unwrap()
        .question
        .as_ref()
        .unwrap()
        .choices[0]
        .id
        .clone();
    let correct_layer = s
        .course
        .slide("slide1")
        .unwrap()
        .question
        .as_ref()
        .unwrap()
        .correct_layer
        .clone()
        .expect("correct layer");
    s.execute(
        "question.set_choice_picture",
        &json!({
            "slide": "slide1",
            "choice": choice_id,
            "src": "assets/sample-choice-photo.png",
            "alt": "Choice photo"
        }),
    )
    .expect("set_choice_picture");
    s.execute(
        "object.add",
        &json!({
            "slide": "slide1",
            "layer": correct_layer,
            "kind": { "type": "image", "src": "assets/feedback-badge.png", "alt": "Badge" },
            "frame": { "x": 20.0, "y": 20.0, "w": 120.0, "h": 90.0 }
        }),
    )
    .expect("add feedback image");

    let mut h = TestHarness::new_with_size(s.course.clone(), (1280.0, 720.0));
    h.editor.ui.ribbon.visible = true;
    h.editor.selection.slide = "slide1".into();
    h.editor.ui.question_form_view = true;
    h.idle_frame();
    h.idle_frame();

    let form = &h.editor.ui.question_form;
    assert_eq!(form.choice_picture_alt_rects.len(), 1);
    let alt_w = form.choice_picture_alt_rects[0].width();
    assert!(
        alt_w >= 120.0,
        "attached choice picture alt text collapsed: {alt_w:.1}"
    );
    let edge = form.prompt_rect.expect("prompt_rect").max.x;
    assert!(
        form.choice_picture_alt_rects[0].max.x <= edge + 2.0,
        "choice picture alt text clipped past right edge: {:.1} > {edge:.1}",
        form.choice_picture_alt_rects[0].max.x
    );

    // 2. Fill-in, Sequence, Matching, Word Bank exceed the old 320/360 px cap at 1536x864.
    for (kind, min_expected_w, setup_cmd) in [
        ("fill_in", 380.0_f32, None),
        ("sequence", 340.0_f32, None),
        ("matching", 380.0_f32, None),
        (
            "word_bank",
            380.0_f32,
            Some((
                "question.add_word_bank_distractor",
                json!({ "slide": "slide1" }),
            )),
        ),
    ] {
        let mut s = Session::blank(kind);
        s.execute(
            "question.insert",
            &json!({ "slide": "slide1", "kind": kind }),
        )
        .expect("question.insert");
        if let Some((cmd, params)) = setup_cmd {
            s.execute(cmd, &params).expect(cmd);
        }
        let mut editor = crate::Editor::new(s.course.clone());
        editor.selection.slide = "slide1".into();
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        coursecraft_render::apply_style(&ctx, coursecraft_render::ThemeMode::Dark);
        let mut wide_max_w = 0.0_f32;
        let mut narrow_max_right = 0.0_f32;

        for width in [1100.0_f32, 320.0_f32] {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 600.0),
                )),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    let Some(slide) = crate::question::sync_question_slide(&mut editor) else {
                        return;
                    };
                    let mut committed = false;
                    let mut structural = Vec::new();
                    match kind {
                        "fill_in" => {
                            crate::question::show_fill_in(
                                &mut editor,
                                ui,
                                &slide,
                                &mut committed,
                                &mut structural,
                                None,
                            );
                        }
                        "sequence" => {
                            crate::question::show_sequence(
                                &mut editor,
                                ui,
                                &slide,
                                &mut committed,
                                &mut structural,
                                None,
                            );
                        }
                        "matching" => {
                            crate::question::show_pairs(
                                &mut editor,
                                ui,
                                &slide,
                                &mut committed,
                                &mut structural,
                                None,
                            );
                        }
                        "word_bank" => {
                            crate::question::show_word_bank(
                                &mut editor,
                                ui,
                                &slide,
                                &mut committed,
                                &mut structural,
                                None,
                            );
                        }
                        _ => {}
                    }
                });
            });
            let mut max_w = 0.0_f32;
            let mut max_right = 0.0_f32;
            for node in output
                .platform_output
                .accesskit_update
                .iter()
                .flat_map(|u| u.nodes.iter())
            {
                if node.1.role() == egui::accesskit::Role::TextInput
                    && let Some(bounds) = node.1.bounds()
                {
                    let w = (bounds.x1 - bounds.x0) as f32;
                    let right = bounds.x1 as f32;
                    if w > max_w {
                        max_w = w;
                    }
                    if right > max_right {
                        max_right = right;
                    }
                }
            }
            output.textures_delta.clear();
            if width > 500.0 {
                wide_max_w = max_w;
            } else {
                narrow_max_right = max_right;
            }
        }
        assert!(
            wide_max_w > min_expected_w,
            "{kind}: answer field at wide width should exceed {min_expected_w:.1}, got {wide_max_w:.1}"
        );
        assert!(
            narrow_max_right <= 322.0,
            "{kind}: answer field overflows 320px inspector: {narrow_max_right:.1}"
        );
    }
}
