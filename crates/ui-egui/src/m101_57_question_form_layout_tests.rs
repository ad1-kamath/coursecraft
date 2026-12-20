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

fn form_metrics(kind: &str, size: (f32, f32)) -> (f32, f32, f32, f32, f32) {
    let h = form_harness(kind, size);
    let form = &h.editor.ui.question_form;
    let prompt = form.prompt_rect.expect("prompt_rect drawn");
    let choice_rects = &form.choice_text_rects;
    assert!(
        !choice_rects.is_empty(),
        "choice text rects should be populated"
    );
    let feedback_rects = &form.feedback_text_rects;
    assert!(
        !feedback_rects.is_empty(),
        "feedback text rects should be populated"
    );
    let choice_min_w = choice_rects
        .iter()
        .map(|r| r.width())
        .fold(f32::INFINITY, f32::min);
    let feedback_min_w = feedback_rects
        .iter()
        .map(|r| r.width())
        .fold(f32::INFINITY, f32::min);
    let choices_right = form.choices_grid_rect.expect("choices_grid_rect").max.x;
    let feedback_right = form.feedback_grid_rect.expect("feedback_grid_rect").max.x;
    (
        choice_min_w,
        feedback_min_w,
        choices_right,
        feedback_right,
        prompt.max.x,
    )
}

#[test]
fn m101_57_choice_fields_take_available_width_across_resolutions() {
    let (cw_1280, fw_1280, cr_1280, fr_1280, edge_1280) =
        form_metrics("multiple_choice", (1280.0, 720.0));
    let (cw_1366, fw_1366, cr_1366, fr_1366, edge_1366) =
        form_metrics("multiple_choice", (1366.0, 768.0));
    let (cw_1536, fw_1536, cr_1536, fr_1536, edge_1536) =
        form_metrics("multiple_choice", (1536.0, 864.0));

    assert!(
        cw_1280 >= 260.0,
        "choice text width at 1280x720 should be >= 260.0, got {cw_1280:.1}"
    );
    assert!(
        cw_1366 > cw_1280,
        "choice text width should grow from 1280x720 ({cw_1280:.1}) to 1366x768 ({cw_1366:.1})"
    );
    assert!(
        cw_1536 > cw_1366,
        "choice text width should grow from 1366x768 ({cw_1366:.1}) to 1536x864 ({cw_1536:.1})"
    );

    assert!(
        fw_1280 >= 160.0,
        "feedback text width at 1280x720 should be >= 160.0, got {fw_1280:.1}"
    );
    assert!(
        fw_1366 > fw_1280,
        "feedback text width should grow from 1280x720 ({fw_1280:.1}) to 1366x768 ({fw_1366:.1})"
    );
    assert!(
        fw_1536 > fw_1366,
        "feedback text width should grow from 1366x768 ({fw_1366:.1}) to 1536x864 ({fw_1536:.1})"
    );
    assert!(
        fw_1536 > 320.0,
        "feedback text width at 1536x864 should exceed old 320 px cap, got {fw_1536:.1}"
    );

    for (tag, cr, fr, edge) in [
        ("1280x720", cr_1280, fr_1280, edge_1280),
        ("1366x768", cr_1366, fr_1366, edge_1366),
        ("1536x864", cr_1536, fr_1536, edge_1536),
    ] {
        assert!(
            cr <= edge + 2.0,
            "{tag}: choices grid clips right edge: {cr:.1} > {edge:.1}"
        );
        assert!(
            fr <= edge + 2.0,
            "{tag}: feedback grid clips right edge: {fr:.1} > {edge:.1}"
        );
    }

    // ByChoice feedback + PerAnswer points + long attached choice picture at 1280x720
    // keeps choice fields >= 180 px without clipping the rightmost column.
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
    let choice_id = q.choices[0].id.clone();
    s.execute("question.set", &json!({ "slide": "slide1", "question": q }))
        .expect("question.set");
    s.execute(
        "question.set_choice_picture",
        &json!({
            "slide": "slide1",
            "choice": choice_id,
            "src": "assets/very-long-choice-diagram-filename-2026.png",
            "alt": "Diagram"
        }),
    )
    .expect("set_choice_picture");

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
    let choices_grid_right = form.choices_grid_rect.expect("choices_grid_rect").max.x;
    assert!(
        choices_grid_right <= edge + 2.0,
        "choices grid with all columns + attached picture clips right edge at 1280x720: {choices_grid_right:.1} > {edge:.1}"
    );
    let feedback_grid = form.feedback_grid_rect.expect("feedback_grid_rect");
    let feedback_grid_right = feedback_grid.max.x;
    assert!(
        feedback_grid_right <= edge + 2.0,
        "feedback grid (ByChoice) clips right edge at 1280x720: {feedback_grid_right:.1} > {edge:.1}"
    );
    let prompt = form.prompt_rect.expect("prompt_rect");
    let remove_choice_nodes: Vec<_> = h
        .last_widgets
        .iter()
        .filter(|w| {
            w.label.as_deref() == Some("Remove choice")
                && w.bounds.min.x >= prompt.min.x - 2.0
                && w.bounds.min.y > prompt.max.y
                && w.bounds.max.y < feedback_grid.min.y
        })
        .collect();
    assert!(
        !remove_choice_nodes.is_empty(),
        "expected Remove choice buttons in Form View"
    );
    for (i, w) in remove_choice_nodes.iter().enumerate() {
        assert!(
            w.bounds.max.x <= edge + 2.0,
            "Remove choice button {i} clips right edge at 1280x720: {:.1} > {edge:.1}",
            w.bounds.max.x
        );
    }
    assert_eq!(form.choice_picture_alt_rects.len(), 1);
    assert!(
        form.choice_picture_alt_rects[0].width() >= 120.0,
        "choice picture alt text too narrow: {:.1}",
        form.choice_picture_alt_rects[0].width()
    );
    assert_eq!(form.choice_picture_remove_rects.len(), 1);
    assert!(
        form.choice_picture_remove_rects[0].max.x <= form.choice_picture_alt_rects[0].max.x + 8.0,
        "attached choice picture header row overflowed alt text width: {:.1} > {:.1}",
        form.choice_picture_remove_rects[0].max.x,
        form.choice_picture_alt_rects[0].max.x
    );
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

        let choices_right = form.choices_grid_rect.expect("choices_grid_rect").max.x;
        assert!(
            choices_right <= edge + 2.0,
            "{tag}: choices grid clipped right edge: {choices_right:.1} > {edge:.1}"
        );
        let feedback_right = form.feedback_grid_rect.expect("feedback_grid_rect").max.x;
        assert!(
            feedback_right <= edge + 2.0,
            "{tag}: feedback grid clipped right edge: {feedback_right:.1} > {edge:.1}"
        );
    }
}

#[test]
fn m101_57_attached_media_alt_and_other_question_kinds_use_available_width() {
    // 1. Attached choice picture and feedback picture with long filenames keep alt text
    //    >= 120 px and never overflow the rightmost column at 1280x720.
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
            "src": "assets/very-long-choice-diagram-filename-2026.png",
            "alt": "Choice photo"
        }),
    )
    .expect("set_choice_picture");
    s.execute(
        "object.add",
        &json!({
            "slide": "slide1",
            "layer": correct_layer,
            "kind": {
                "type": "image",
                "src": "assets/very-long-feedback-badge-filename-2026.png",
                "alt": "Badge"
            },
            "frame": { "x": 20.0, "y": 20.0, "w": 120.0, "h": 90.0 }
        }),
    )
    .expect("add feedback image");
    s.execute(
        "object.add",
        &json!({
            "slide": "slide1",
            "kind": {
                "type": "image",
                "src": "assets/question-hero.png",
                "alt": "Hero"
            },
            "frame": { "x": 20.0, "y": 20.0, "w": 120.0, "h": 90.0 }
        }),
    )
    .expect("add base image");

    let mut h = TestHarness::new_with_size(s.course.clone(), (1280.0, 720.0));
    h.editor.ui.ribbon.visible = true;
    h.editor.selection.slide = "slide1".into();
    h.editor.ui.question_form_view = true;
    h.idle_frame();
    h.idle_frame();

    let form = &h.editor.ui.question_form;
    let edge = form.prompt_rect.expect("prompt_rect").max.x;
    assert_eq!(form.choice_picture_alt_rects.len(), 1);
    let choice_alt = form.choice_picture_alt_rects[0];
    assert!(
        choice_alt.width() >= 120.0,
        "attached choice picture alt text collapsed: {:.1}",
        choice_alt.width()
    );
    assert!(
        choice_alt.max.x <= edge + 2.0,
        "choice picture alt text clipped past right edge: {:.1} > {edge:.1}",
        choice_alt.max.x
    );

    assert_eq!(form.choice_picture_remove_rects.len(), 1);
    assert!(
        form.choice_picture_remove_rects[0].max.x <= choice_alt.max.x + 8.0,
        "choice picture filename row overflowed compact width: {:.1} > {:.1}",
        form.choice_picture_remove_rects[0].max.x,
        choice_alt.max.x
    );

    assert_eq!(form.feedback_media_alt_rects.len(), 1);
    let fb_alt = form.feedback_media_alt_rects[0];
    assert!(
        fb_alt.width() >= 120.0,
        "attached feedback picture alt text collapsed: {:.1}",
        fb_alt.width()
    );
    assert!(
        fb_alt.max.x <= edge + 2.0,
        "feedback picture alt text clipped past right edge: {:.1} > {edge:.1}",
        fb_alt.max.x
    );
    assert_eq!(form.feedback_media_remove_rects.len(), 1);
    assert!(
        form.feedback_media_remove_rects[0].max.x <= fb_alt.max.x + 8.0,
        "feedback picture filename row overflowed compact width: {:.1} > {:.1}",
        form.feedback_media_remove_rects[0].max.x,
        fb_alt.max.x
    );

    let choices_right = form.choices_grid_rect.expect("choices_grid_rect").max.x;
    assert!(
        choices_right <= edge + 2.0,
        "choices grid with long picture filename clipped right edge at 1280x720: {choices_right:.1} > {edge:.1}"
    );
    let feedback_right = form.feedback_grid_rect.expect("feedback_grid_rect").max.x;
    assert!(
        feedback_right <= edge + 2.0,
        "feedback grid with long picture filename clipped right edge at 1280x720: {feedback_right:.1} > {edge:.1}"
    );

    // Base-layer media alt text uses responsive width (> old 220 px fixed cap) at 1536x864.
    let mut h_wide = TestHarness::new_with_size(s.course.clone(), (1536.0, 864.0));
    h_wide.editor.ui.ribbon.visible = true;
    h_wide.editor.selection.slide = "slide1".into();
    h_wide.editor.ui.question_form_view = true;
    h_wide.idle_frame();
    h_wide.idle_frame();
    let wide_form = &h_wide.editor.ui.question_form;
    let wide_edge = wide_form.prompt_rect.expect("prompt_rect").max.x;
    assert_eq!(wide_form.media_alt_rects.len(), 1);
    assert!(
        wide_form.media_alt_rects[0].width() > 220.0,
        "base media alt text should exceed 220 px at 1536x864, got {:.1}",
        wide_form.media_alt_rects[0].width()
    );
    assert!(
        wide_form.media_alt_rects[0].max.x <= wide_edge + 2.0,
        "base media alt text clipped right edge at 1536x864: {:.1} > {wide_edge:.1}",
        wide_form.media_alt_rects[0].max.x
    );

    // 2. Fill-in, Sequence, Matching, Word Bank exceed the old 320/360 px cap in Form View
    //    at 1536x864 while still fitting inside the 320 px inspector without overflow.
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
        assert_other_question_kind_widths(kind, min_expected_w, setup_cmd);
    }
}

fn assert_other_question_kind_widths(
    kind: &str,
    min_expected_w: f32,
    setup_cmd: Option<(&str, serde_json::Value)>,
) {
    let mut s = Session::blank(kind);
    s.execute(
        "question.insert",
        &json!({ "slide": "slide1", "kind": kind }),
    )
    .expect("question.insert");
    if let Some((cmd, params)) = setup_cmd {
        s.execute(cmd, &params).expect(cmd);
    }

    // Wide check in real Form View at 1536x864.
    let mut h = TestHarness::new_with_size(s.course.clone(), (1536.0, 864.0));
    h.editor.ui.ribbon.visible = true;
    h.editor.selection.slide = "slide1".into();
    h.editor.ui.question_form_view = true;
    h.idle_frame();
    h.idle_frame();

    let prompt = h.editor.ui.question_form.prompt_rect.expect("prompt_rect");
    let fb_top = h
        .editor
        .ui
        .question_form
        .feedback_grid_rect
        .expect("feedback_grid_rect")
        .min
        .y;
    let mut wide_max_w = 0.0_f32;
    let mut wide_max_right = 0.0_f32;
    for w in &h.last_widgets {
        if w.role == egui::accesskit::Role::TextInput
            && w.bounds.min.x >= prompt.min.x - 2.0
            && w.bounds.min.x < prompt.max.x
            && w.bounds.min.y > prompt.max.y
            && w.bounds.max.y < fb_top
        {
            wide_max_w = wide_max_w.max(w.bounds.width());
            wide_max_right = wide_max_right.max(w.bounds.max.x);
        }
    }
    assert!(
        wide_max_w > min_expected_w,
        "{kind}: Form View answer field at 1536x864 should exceed {min_expected_w:.1}, got {wide_max_w:.1}"
    );
    assert!(
        wide_max_right <= prompt.max.x + 2.0,
        "{kind}: Form View answer field at 1536x864 clipped right edge: {wide_max_right:.1} > {:.1}",
        prompt.max.x
    );

    // Narrow check in a 320 px inspector panel (includes both single-line and multiline inputs).
    let mut editor = crate::Editor::new(s.course.clone());
    editor.selection.slide = "slide1".into();
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    coursecraft_render::apply_style(&ctx, coursecraft_render::ThemeMode::Dark);
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(320.0, 600.0),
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
    let mut narrow_max_right = 0.0_f32;
    for node in output
        .platform_output
        .accesskit_update
        .iter()
        .flat_map(|u| u.nodes.iter())
    {
        if matches!(
            node.1.role(),
            egui::accesskit::Role::TextInput | egui::accesskit::Role::MultilineTextInput
        ) && let Some(bounds) = node.1.bounds()
        {
            narrow_max_right = narrow_max_right.max(bounds.x1 as f32);
        }
    }
    output.textures_delta.clear();
    assert!(
        narrow_max_right > 0.0,
        "{kind}: expected at least one text input in 320px inspector"
    );
    assert!(
        narrow_max_right <= 322.0,
        "{kind}: answer field overflows 320px inspector: {narrow_max_right:.1}"
    );
}

#[test]
fn hunt0170_c_question_form_clips_columns_at_minimum_window_1024x600() {
    for size in [(1024.0, 600.0), (800.0, 600.0)] {
        for kind in ["multiple_choice", "multiple_response", "likert", "matching"] {
            let h = form_harness(kind, size);
            let form = &h.editor.ui.question_form;
            let prompt = form.prompt_rect.expect("prompt_rect drawn");
            let edge = prompt.max.x;
            let tag = format!("{kind} at {}x{}", size.0, size.1);
            if let Some(grid) = form.choices_grid_rect {
                assert!(
                    grid.max.x <= edge + 2.0,
                    "{tag}: choices grid clips right edge: {:.1} > {edge:.1}",
                    grid.max.x
                );
            }
            if let Some(grid) = form.feedback_grid_rect {
                assert!(
                    grid.max.x <= edge + 2.0,
                    "{tag}: feedback grid clips right edge: {:.1} > {edge:.1}",
                    grid.max.x
                );
            }
            for (what, rects) in [
                ("choice text", &form.choice_text_rects),
                ("feedback text", &form.feedback_text_rects),
                ("choice picture add", &form.choice_picture_add_rects),
                ("feedback media menu", &form.feedback_media_menu_rects),
            ] {
                for (i, r) in rects.iter().enumerate() {
                    assert!(
                        r.max.x <= edge + 2.0,
                        "{tag}: {what} {i} clips right edge: {:.1} > {edge:.1}",
                        r.max.x
                    );
                    assert!(
                        r.height() <= 34.0,
                        "{tag}: {what} {i} wrapped: height {:.1}",
                        r.height()
                    );
                }
            }
            for (what, rect) in [
                ("media menu", form.media_menu_rect),
                ("audio menu", form.audio_menu_rect),
            ] {
                if let Some(r) = rect {
                    assert!(
                        r.max.x <= edge + 2.0,
                        "{tag}: {what} clips right edge: {:.1} > {edge:.1}",
                        r.max.x
                    );
                    assert!(
                        r.height() <= 34.0,
                        "{tag}: {what} wrapped: height {:.1}",
                        r.height()
                    );
                }
            }
        }
    }
}

#[test]
fn hunt0170_c_question_form_200_choices_and_10k_feedback_show_without_clipping() {
    let mut s = Session::blank("Hunt200");
    s.execute(
        "question.insert",
        &json!({ "slide": "slide1", "kind": "multiple_choice" }),
    )
    .expect("question.insert");
    let mut q = s.course.slide("slide1").unwrap().question.clone().unwrap();
    q.choices = (0..200)
        .map(|i| coursecraft_course::Choice {
            id: format!("c{i}"),
            text: format!("Choice number {i}"),
            correct: i == 0,
            points: 0,
            feedback_layer: None,
            picture: None,
            frame: None,
            object: None,
        })
        .collect();
    s.execute("question.set", &json!({ "slide": "slide1", "question": q }))
        .expect("question.set 200 choices");

    let long_feedback = "F".repeat(10_000);
    {
        let slide = s.course.slide("slide1").unwrap();
        let layer_id = slide
            .question
            .as_ref()
            .unwrap()
            .incorrect_layer
            .clone()
            .expect("incorrect layer");
        let _ = slide;
        let slide = s.course.slide_mut("slide1").unwrap();
        let layer = slide
            .layers
            .iter_mut()
            .find(|l| l.id == layer_id)
            .expect("layer");
        let obj = layer
            .objects
            .iter_mut()
            .find(|o| matches!(o.kind, coursecraft_course::ObjectKind::Text { .. }))
            .expect("feedback text object");
        if let coursecraft_course::ObjectKind::Text {
            text,
            runs,
            paragraphs,
            ..
        } = &mut obj.kind
        {
            *text = long_feedback.clone();
            runs.clear();
            paragraphs.clear();
        }
    }

    let mut h = TestHarness::new_with_size(s.course.clone(), (1280.0, 720.0));
    h.editor.ui.ribbon.visible = true;
    h.editor.selection.slide = "slide1".into();
    h.editor.ui.question_form_view = true;
    h.idle_frame();
    h.idle_frame();
    let form = &h.editor.ui.question_form;
    assert_eq!(
        form.choice_text_rects.len(),
        200,
        "all 200 choice fields drawn"
    );
    let prompt = form.prompt_rect.expect("prompt_rect");
    let grid = form.choices_grid_rect.expect("choices_grid_rect");
    assert!(
        grid.max.x <= prompt.max.x + 2.0,
        "200-choice grid clips right edge: {:.1} > {:.1}",
        grid.max.x,
        prompt.max.x
    );
}

fn hunt_long_feedback_harness() -> (TestHarness, String) {
    let mut s = Session::blank("HuntLongFeedback");
    s.execute(
        "question.insert",
        &json!({ "slide": "slide1", "kind": "multiple_choice" }),
    )
    .expect("question.insert");
    let long_feedback = "F".repeat(10_000);
    let layer_id = {
        let slide = s.course.slide("slide1").unwrap();
        let q = slide.question.as_ref().unwrap();
        let layer_id = q.incorrect_layer.clone().expect("incorrect layer");
        let slide = s.course.slide_mut("slide1").unwrap();
        let layer = slide
            .layers
            .iter_mut()
            .find(|l| l.id == layer_id)
            .expect("layer");
        let body_id = coursecraft_course::feedback_body_object_id(layer)
            .expect("feedback body id")
            .to_owned();
        let obj = layer
            .objects
            .iter_mut()
            .find(|o| o.id == body_id)
            .expect("feedback text object");
        if let coursecraft_course::ObjectKind::Text {
            text,
            runs,
            paragraphs,
            ..
        } = &mut obj.kind
        {
            *text = long_feedback.clone();
            runs.clear();
            paragraphs.clear();
        }
        layer_id
    };
    let mut h = TestHarness::new_with_size(s.course.clone(), (1280.0, 1600.0));
    h.editor.ui.ribbon.visible = true;
    h.editor.selection.slide = "slide1".into();
    h.editor.ui.question_form_view = true;
    h.idle_frame();
    h.idle_frame();
    assert!(
        h.editor.ui.question_form.feedback_text_rects.len() >= 2,
        "expected Correct and Incorrect feedback fields, got {:?}",
        h.editor.ui.question_form.feedback_text_rects
    );
    (h, layer_id)
}

#[test]
fn hunt0170_c_question_form_10k_feedback_field_grows_thousands_of_px() {
    let (h, _) = hunt_long_feedback_harness();
    let field = h.editor.ui.question_form.feedback_text_rects[1];
    let central = h.central_panel_rect();
    assert!(
        field.height() <= 200.0,
        "10k-char Feedback text grows the single-row field to {:.1} px tall (rect {field:?}, central {central:?})",
        field.height()
    );
}

#[test]
fn hunt0170_c_question_form_cannot_save_a_10k_feedback_edit() {
    let (mut h, layer_id) = hunt_long_feedback_harness();
    let field = h.editor.ui.question_form.feedback_text_rects[1];
    let prompt = h.editor.ui.question_form.prompt_rect.expect("prompt_rect");
    h.click_at(egui::pos2(field.left() + 10.0, field.top() + 10.0));
    h.idle_frame();
    let focused = h.ctx.memory(|m| m.focused());
    assert!(
        focused.is_some(),
        "clicking the top of the feedback field focuses it"
    );
    h.type_text("Z");
    h.idle_frame();
    // Blur the feedback field by clicking the prompt.
    h.click_at(prompt.center());
    h.idle_frame();
    h.idle_frame();
    let slide = h.editor.session.course.slide("slide1").unwrap();
    let layer = slide.layer(&layer_id).expect("layer");
    let body_id = coursecraft_course::feedback_body_object_id(layer).expect("body id");
    let stored = layer
        .objects
        .iter()
        .find(|o| o.id == body_id)
        .and_then(|o| match &o.kind {
            coursecraft_course::ObjectKind::Text { text, .. } => Some(text.clone()),
            _ => None,
        })
        .expect("text");
    assert!(
        stored.contains('Z') || stored.len() != 10_000,
        "typing into a 10k-char feedback field did not save to the course (stored len {}); last_error={:?}",
        stored.len(),
        h.editor.ui.last_error
    );
}

#[test]
fn feedback_import_and_byte_budget() {
    let (h, layer) = hunt_long_feedback_harness();
    let mut small = TestHarness::new_with_size(h.editor.session.course.clone(), (1024.0, 600.0));
    small.editor.ui.question_form_view = true;
    for _ in 0..5 {
        small.idle_frame();
    }
    let form = &small.editor.ui.question_form;
    assert!(form.feedback_grid_rect.unwrap().right() <= 1024.0);
    let menus = &form.feedback_media_menu_rects;
    assert!((menus[0].left() - menus[1].left()).abs() < 1.0);
    for pending in [false, true] {
        for front in [false, true] {
            let (mut h, _) = hunt_long_feedback_harness();
            let field = h.editor.ui.question_form.feedback_text_rects[1];
            let prompt = h.editor.ui.question_form.prompt_rect.unwrap();
            let original = h.editor.session.course.clone();
            h.click_at(field.left_top() + egui::vec2(8.0, 8.0));
            h.editor.flush_pending_edits();
            h.click_at(prompt.center());
            assert_eq!(h.editor.session.course, original);
            h.click_at(field.left_top() + egui::vec2(8.0, 8.0));
            h.press(egui::Key::A, egui::Modifiers::COMMAND);
            h.type_text(&"x".repeat(4094));
            if front {
                h.press(egui::Key::A, egui::Modifiers::COMMAND);
                h.press(egui::Key::ArrowLeft, egui::Modifiers::NONE);
            }
            h.frame(vec![egui::Event::Paste("é😀".into())]);
            if pending {
                h.editor.flush_pending_edits();
            } else {
                h.click_at(prompt.center());
                h.idle_frame();
            }
            let layer = h
                .editor
                .session
                .course
                .slide("slide1")
                .unwrap()
                .layer(&layer)
                .unwrap();
            let id = coursecraft_course::feedback_body_object_id(layer).unwrap();
            let obj = layer.objects.iter().find(|o| o.id == id).unwrap();
            let expected = if front {
                format!("é{}", "x".repeat(4094))
            } else {
                format!("{}é", "x".repeat(4094))
            };
            assert!(
                matches!(&obj.kind, coursecraft_course::ObjectKind::Text { text, .. } if text == &expected),
                "front={front} pending={pending} {:?}",
                obj.kind
            );
        }
    }
}
